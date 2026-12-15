use std::{
    collections::BTreeMap,
    io::{Read, Write},
    net::{
        IpAddr, Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream, ToSocketAddrs, UdpSocket,
    },
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::configuration::Digest;

use super::{
    CidrNetwork, Destination, DnsName, EffectiveNetworkInput, IpAddress,
    KubernetesPolicyListenerBinding, ManagedRouteProtocol, NetworkError, NetworkErrorCode,
    NetworkId, NetworkPolicyPlan, NetworkProvider, NetworkRoute, PolicyRouteListener,
    PolicyUpstreamTls, TransportProtocol,
};

const LOOPBACK: Ipv4Addr = Ipv4Addr::LOCALHOST;
const SERVICE_POLL: Duration = Duration::from_millis(20);
const IO_TIMEOUT: Duration = Duration::from_secs(10);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
// Across all routes of this service. Each relay may own two copy workers.
const MAX_TCP_CONNECTIONS: usize = 128;
const MAX_DNS_MESSAGE: usize = 4096;
const MAX_TLS_CLIENT_HELLO: usize = 64 * 1024;

#[derive(Clone)]
struct ListenerNetwork {
    provider: NetworkProvider,
    bind_address: Ipv4Addr,
    peers: Vec<IpAddr>,
    protected_addresses: Vec<IpAddress>,
    protected_cidrs: Vec<CidrNetwork>,
}

impl Default for ListenerNetwork {
    fn default() -> Self {
        Self {
            provider: NetworkProvider::Docker,
            bind_address: LOOPBACK,
            peers: Vec::new(),
            protected_addresses: Vec::new(),
            protected_cidrs: Vec::new(),
        }
    }
}

impl ListenerNetwork {
    fn permits_peer(&self, peer: IpAddr) -> bool {
        self.peers.is_empty() || self.peers.contains(&peer)
    }

    fn resolve(&self, host: &str, port: u16) -> Option<Vec<SocketAddr>> {
        self.checked_targets((host, port).to_socket_addrs().ok()?.collect())
    }

    fn checked_targets(&self, mut addresses: Vec<SocketAddr>) -> Option<Vec<SocketAddr>> {
        // Peer authentication never authorizes an upstream. Reject a mixed
        // answer as a unit and dial only these sockets, without another lookup.
        if addresses.iter().any(|address| self.protected(address.ip())) {
            return None;
        }
        if self.provider == NetworkProvider::KubernetesHosting {
            addresses.retain(SocketAddr::is_ipv4);
        }
        (!addresses.is_empty()).then_some(addresses)
    }

    fn protected(&self, ip: IpAddr) -> bool {
        if self.peers.contains(&ip) {
            return true;
        }
        let candidate = match ip {
            IpAddr::V4(address) => address,
            IpAddr::V6(address) => {
                // Native IPv6 upstreams must be global unicast. Exclude
                // 6to4, Teredo and the two documentation prefixes as well.
                let [first, second, ..] = address.segments();
                return !(0x2000..=0x3fff).contains(&first)
                    || first == 0x2002
                    || (first == 0x2001 && matches!(second, 0 | 0xdb8))
                    || (first == 0x3fff && second < 0x1000);
            }
        };
        candidate.is_loopback()
            || candidate.is_private()
            || candidate.is_link_local()
            || candidate.is_multicast()
            || candidate.is_documentation()
            // This network, reserved/broadcast, carrier NAT, benchmarking
            // (including our synthetic DNS range), IETF protocol assignments
            // and the Azure platform virtual IP.
            || matches!(
                candidate.octets(),
                [0 | 240..=255, ..]
                    | [100, 64..=127, ..]
                    | [198, 18..=19, ..]
                    | [192, 0, 0, _]
                    | [168, 63, 129, 16]
            )
            || self
                .protected_addresses
                .contains(&IpAddress::Ipv4 { address: candidate })
            || self.protected_cidrs.iter().any(|cidr| match cidr {
                CidrNetwork::Ipv4 {
                    address,
                    prefix_length,
                } => {
                    let mask = u32::MAX
                        .checked_shl(32 - u32::from(*prefix_length))
                        .unwrap_or(0);
                    u32::from(candidate) & mask == u32::from(*address)
                }
                CidrNetwork::Ipv6 { .. } => false,
            })
    }
}

/// Deterministic physical ports for the same merged routes used by the native
/// gateway. Several logical route IDs may identify one identical listener.
pub fn kubernetes_policy_routes(
    input: &EffectiveNetworkInput,
) -> Result<Vec<PolicyRouteListener>, NetworkError> {
    let binding = kubernetes_service_binding(input, &super::kubernetes_policy_id(input)?)?;
    let routes: Vec<_> = binding
        .routes
        .into_iter()
        .flat_map(|route| {
            route
                .route_ids
                .into_iter()
                .map(move |route_id| PolicyRouteListener {
                    route_id,
                    protocol: match route.protocol {
                        GatewayTransport::Tcp => TransportProtocol::Tcp,
                        GatewayTransport::Udp => TransportProtocol::Udp,
                    },
                    synthetic_address: IpAddress::Ipv4 {
                        address: route.synthetic_ipv4,
                    },
                    service_port: route.host_loopback_port,
                    target_port: route.host_loopback_port,
                    upstream_tls: if route.exact_sni_required {
                        PolicyUpstreamTls::RequiredExactSni
                    } else {
                        PolicyUpstreamTls::RouteDeclared
                    },
                    route_port: route.destination_port,
                })
        })
        .collect();
    if routes.len() > 256 {
        return Err(service_error(
            "policy listener routes exceed the single-environment bound",
        ));
    }
    Ok(routes)
}

fn kubernetes_service_binding(
    input: &EffectiveNetworkInput,
    policy_id: &NetworkId,
) -> Result<HostPolicyServiceBinding, NetworkError> {
    let routes = collect_hostname_routes(input)?;
    if routes.is_empty() || routes.len() > 256 {
        return Err(service_error(
            "policy services require between one and 256 listeners",
        ));
    }
    let mut addresses = BTreeMap::new();
    let mut bindings = Vec::with_capacity(routes.len());
    for (index, route) in routes.into_iter().enumerate() {
        let next = synthetic_address(addresses.len())?;
        let address = *addresses.entry(route.destination.clone()).or_insert(next);
        bindings.push(route.binding(address, 20000 + index as u16));
    }
    service_binding(policy_id, 1053, bindings)
}

fn service_binding(
    policy_id: &NetworkId,
    resolver_port: u16,
    routes: Vec<HostnameRouteBinding>,
) -> Result<HostPolicyServiceBinding, NetworkError> {
    let gateway_identity_digest =
        Digest::of_json(&json!({"policyId": policy_id, "routes": &routes}))
            .map_err(|_| service_error("gateway identity could not be canonicalized"))?;
    let resolver_identity_digest = Digest::of_json(&json!({
        "policyId": policy_id, "hostLoopbackPort": resolver_port,
        "answers": routes.iter().map(|route| (&route.destination_dns_name, route.synthetic_ipv4)).collect::<Vec<_>>(),
    })).map_err(|_| service_error("resolver identity could not be canonicalized"))?;
    Ok(HostPolicyServiceBinding {
        policy_id: policy_id.clone(),
        resolver_host_loopback_port: resolver_port,
        routes,
        gateway_identity_digest,
        resolver_identity_digest,
    })
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum GatewayTransport {
    Tcp,
    Udp,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HostnameRouteBinding {
    pub route_ids: Vec<NetworkId>,
    pub destination_dns_name: DnsName,
    pub protocol: GatewayTransport,
    pub destination_port: u16,
    pub synthetic_ipv4: Ipv4Addr,
    pub host_loopback_port: u16,
    /// Managed routes require a TLS greeting. Ordinary routes check its name
    /// when present, while allowing other protocols without a greeting wait.
    pub exact_sni_required: bool,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HostPolicyServiceBinding {
    pub policy_id: NetworkId,
    pub resolver_host_loopback_port: u16,
    pub routes: Vec<HostnameRouteBinding>,
    pub gateway_identity_digest: Digest,
    pub resolver_identity_digest: Digest,
}

impl HostPolicyServiceBinding {
    pub fn validate_for(&self, policy: &NetworkPolicyPlan) -> Result<(), NetworkError> {
        let expected = collect_hostname_routes(&policy.input)?;
        if self.policy_id != policy.policy_id
            || self.resolver_host_loopback_port == 0
            || self.routes.len() != expected.len()
        {
            return Err(service_error(
                "host policy service binding does not match the compiled policy",
            ));
        }
        let mut endpoint_ids = std::collections::BTreeSet::new();
        let mut synthetic_by_name = BTreeMap::new();
        for (binding, expected) in self.routes.iter().zip(expected.iter()) {
            if binding.route_ids != expected.route_ids
                || binding.destination_dns_name != expected.destination
                || binding.protocol != expected.protocol
                || binding.destination_port != expected.port
                || binding.host_loopback_port == 0
                || binding.exact_sni_required != expected.exact_sni_required
                || !endpoint_ids.insert((binding.protocol, binding.host_loopback_port))
            {
                return Err(service_error(
                    "host policy route binding does not match the compiled policy",
                ));
            }
            match synthetic_by_name
                .insert(binding.destination_dns_name.clone(), binding.synthetic_ipv4)
            {
                Some(previous) if previous != binding.synthetic_ipv4 => {
                    return Err(service_error(
                        "one hostname is bound to conflicting synthetic addresses",
                    ));
                }
                _ => {}
            }
        }
        let gateway = Digest::of_json(&json!({
            "policyId": &policy.policy_id,
            "routes": &self.routes,
        }))
        .map_err(|_| service_error("gateway identity could not be canonicalized"))?;
        let resolver = Digest::of_json(&json!({
            "policyId": &policy.policy_id,
            "hostLoopbackPort": self.resolver_host_loopback_port,
            "answers": self.routes.iter().map(|binding| (
                &binding.destination_dns_name,
                binding.synthetic_ipv4,
            )).collect::<Vec<_>>(),
        }))
        .map_err(|_| service_error("resolver identity could not be canonicalized"))?;
        if gateway == self.gateway_identity_digest && resolver == self.resolver_identity_digest {
            Ok(())
        } else {
            Err(service_error(
                "host policy service identity digest is stale",
            ))
        }
    }
}

pub struct HostPolicyServices {
    policy: NetworkPolicyPlan,
    binding: HostPolicyServiceBinding,
    stopping: Arc<AtomicBool>,
    healthy: Arc<AtomicBool>,
    listener_threads: Vec<JoinHandle<()>>,
    connection_threads: Arc<Mutex<Vec<JoinHandle<()>>>>,
    health: HostPolicyServiceHealth,
    network: ListenerNetwork,
}

/// Cloneable liveness signal for the exact native-host policy services.
#[derive(Clone)]
pub struct HostPolicyServiceHealth {
    current: Arc<Mutex<ServiceLiveness>>,
}

struct ServiceLiveness {
    stopping: Arc<AtomicBool>,
    healthy: Arc<AtomicBool>,
}

impl HostPolicyServiceHealth {
    #[must_use]
    pub fn is_healthy(&self) -> bool {
        self.current.lock().is_ok_and(|current| {
            !current.stopping.load(Ordering::Acquire) && current.healthy.load(Ordering::Acquire)
        })
    }
}

impl HostPolicyServices {
    pub fn start_kubernetes(
        policy: &NetworkPolicyPlan,
        binding: &KubernetesPolicyListenerBinding,
        peers: &[IpAddress],
        protected_addresses: &[IpAddress],
        protected_cidrs: &[CidrNetwork],
    ) -> Result<Self, NetworkError> {
        policy.validate()?;
        binding.validate_for(&policy.input)?;
        if binding.policy_id != policy.policy_id
            || policy.listener_binding_digest.as_ref() != Some(&binding.canonical_digest()?)
            || !(1..=2).contains(&peers.len())
            || peers
                .iter()
                .any(|peer| !matches!(peer, IpAddress::Ipv4 { .. }))
            || protected_addresses.is_empty()
            || protected_cidrs.is_empty()
        {
            return Err(service_error(
                "policy services require exact environment and cluster bindings",
            ));
        }
        for cidr in protected_cidrs {
            cidr.validate()?;
        }
        let recorded = kubernetes_service_binding(&policy.input, &policy.policy_id)?;
        Self::bind(
            policy,
            Some(&recorded),
            ListenerNetwork {
                provider: NetworkProvider::KubernetesHosting,
                bind_address: Ipv4Addr::UNSPECIFIED,
                peers: peers
                    .iter()
                    .map(|peer| match peer {
                        IpAddress::Ipv4 { address } => IpAddr::V4(*address),
                        IpAddress::Ipv6 { address } => IpAddr::V6(*address),
                    })
                    .collect(),
                protected_addresses: protected_addresses.to_vec(),
                protected_cidrs: protected_cidrs.to_vec(),
            },
        )
    }

    pub fn start(policy: &NetworkPolicyPlan) -> Result<Self, NetworkError> {
        Self::bind(policy, None, ListenerNetwork::default())
    }

    /// Rebind the exact recorded routes and resolver. Occupied or changed
    /// endpoints fail closed; restoration never selects replacement ports.
    pub fn restore(
        policy: &NetworkPolicyPlan,
        binding: &HostPolicyServiceBinding,
    ) -> Result<Self, NetworkError> {
        binding.validate_for(policy)?;
        Self::bind(policy, Some(binding), ListenerNetwork::default())
    }

    /// Retain the exact recorded endpoints while the Controller retries their
    /// restoration. An unavailable endpoint never becomes a replacement grant.
    pub fn resume(
        policy: &NetworkPolicyPlan,
        binding: &HostPolicyServiceBinding,
    ) -> Result<Self, NetworkError> {
        policy.validate()?;
        binding.validate_for(policy)?;
        Ok(Self::unavailable(policy, binding.clone()))
    }

    fn unavailable(policy: &NetworkPolicyPlan, binding: HostPolicyServiceBinding) -> Self {
        let stopping = Arc::new(AtomicBool::new(false));
        let healthy = Arc::new(AtomicBool::new(false));
        Self {
            policy: policy.clone(),
            network: ListenerNetwork::default(),
            binding,
            stopping: Arc::clone(&stopping),
            healthy: Arc::clone(&healthy),
            listener_threads: Vec::new(),
            connection_threads: Arc::new(Mutex::new(Vec::new())),
            health: HostPolicyServiceHealth {
                current: Arc::new(Mutex::new(ServiceLiveness { stopping, healthy })),
            },
        }
    }

    fn bind(
        policy: &NetworkPolicyPlan,
        recorded: Option<&HostPolicyServiceBinding>,
        network: ListenerNetwork,
    ) -> Result<Self, NetworkError> {
        policy.validate()?;
        let routes = collect_hostname_routes(&policy.input)?;
        if routes.is_empty() {
            return Err(service_error(
                "host policy services require at least one compiled hostname route",
            ));
        }

        let mut bindings = Vec::with_capacity(routes.len());
        let mut synthetic_by_name = BTreeMap::new();
        // Own each worker as it starts so a later bind failure stops and
        // releases every endpoint from this attempt.
        let mut services = Self::unavailable(
            policy,
            HostPolicyServiceBinding {
                policy_id: policy.policy_id.clone(),
                resolver_host_loopback_port: 0,
                routes: Vec::new(),
                gateway_identity_digest: Digest::of_text("pending-gateway"),
                resolver_identity_digest: Digest::of_text("pending-resolver"),
            },
        );
        services.network = network.clone();
        let stopping = Arc::clone(&services.stopping);
        let healthy = Arc::clone(&services.healthy);
        let connection_threads = Arc::clone(&services.connection_threads);
        healthy.store(true, Ordering::Release);
        for (index, mut route) in routes.into_iter().enumerate() {
            route.network = network.clone();
            let next_address = synthetic_address(synthetic_by_name.len())?;
            let synthetic_ipv4 = recorded.map_or_else(
                || {
                    *synthetic_by_name
                        .entry(route.destination.clone())
                        .or_insert(next_address)
                },
                |binding| binding.routes[index].synthetic_ipv4,
            );
            let requested_port =
                recorded.map_or(0, |binding| binding.routes[index].host_loopback_port);
            match route.protocol {
                GatewayTransport::Tcp => {
                    let listener = TcpListener::bind((network.bind_address, requested_port))
                        .map_err(|_| {
                            service_error("host policy gateway could not bind loopback")
                        })?;
                    listener.set_nonblocking(true).map_err(|_| {
                        service_error("host policy gateway could not become nonblocking")
                    })?;
                    let port = listener
                        .local_addr()
                        .map_err(|_| service_error("host policy gateway identity is unavailable"))?
                        .port();
                    let route_for_thread = route.clone();
                    let stop = Arc::clone(&stopping);
                    let connections = Arc::clone(&connection_threads);
                    let health = Arc::clone(&healthy);
                    services.listener_threads.push(thread::spawn(move || {
                        serve_tcp_route(listener, route_for_thread, stop, connections);
                        health.store(false, Ordering::Release);
                    }));
                    bindings.push(route.binding(synthetic_ipv4, port));
                }
                GatewayTransport::Udp => {
                    let socket =
                        UdpSocket::bind((network.bind_address, requested_port)).map_err(|_| {
                            service_error("host policy gateway could not bind loopback")
                        })?;
                    socket
                        .set_read_timeout(Some(SERVICE_POLL))
                        .map_err(|_| service_error("host UDP policy gateway is unavailable"))?;
                    let port = socket
                        .local_addr()
                        .map_err(|_| service_error("host policy gateway identity is unavailable"))?
                        .port();
                    let route_for_thread = route.clone();
                    let stop = Arc::clone(&stopping);
                    let health = Arc::clone(&healthy);
                    services.listener_threads.push(thread::spawn(move || {
                        serve_udp_route(socket, route_for_thread, stop, RouteTarget::resolve);
                        health.store(false, Ordering::Release);
                    }));
                    bindings.push(route.binding(synthetic_ipv4, port));
                }
            }
        }

        let (resolver_port, resolver_threads) = start_resolver(
            &bindings,
            recorded.map_or(0, |binding| binding.resolver_host_loopback_port),
            Arc::clone(&stopping),
            Arc::clone(&healthy),
            network,
        )?;
        services.listener_threads.extend(resolver_threads);
        services.binding = service_binding(&policy.policy_id, resolver_port, bindings)?;
        Ok(services)
    }

    #[must_use]
    pub fn binding(&self) -> &HostPolicyServiceBinding {
        &self.binding
    }

    #[must_use]
    pub fn is_healthy(&self) -> bool {
        self.health_handle().is_healthy()
            && self
                .listener_threads
                .iter()
                .all(|thread| !thread.is_finished())
    }

    #[must_use]
    pub fn health_handle(&self) -> HostPolicyServiceHealth {
        self.health.clone()
    }

    /// Called by the existing Controller after a service failure. Monitor
    /// handles follow the restored instance only after every exact bind succeeds.
    pub fn recover(&mut self) -> Result<bool, NetworkError> {
        if self.is_healthy() {
            return Ok(false);
        }
        self.stop_workers();
        let mut restored = Self::bind(&self.policy, Some(&self.binding), self.network.clone())?;
        *self
            .health
            .current
            .lock()
            .map_err(|_| service_error("policy service health is unavailable"))? =
            ServiceLiveness {
                stopping: Arc::clone(&restored.stopping),
                healthy: Arc::clone(&restored.healthy),
            };
        restored.health = self.health.clone();
        *self = restored;
        Ok(true)
    }

    fn stop_workers(&mut self) {
        self.stopping.store(true, Ordering::Release);
        self.healthy.store(false, Ordering::Release);
        for thread in self.listener_threads.drain(..) {
            let _ = thread.join();
        }
    }
}

impl Drop for HostPolicyServices {
    fn drop(&mut self) {
        self.stop_workers();
        let mut connections = self
            .connection_threads
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        join_finished_connections(&mut connections);
    }
}

fn join_finished_connections(connections: &mut Vec<JoinHandle<()>>) {
    for thread in connections.drain(..) {
        if thread.is_finished() {
            let _ = thread.join();
        }
    }
}

#[derive(Clone)]
struct RouteTarget {
    network: ListenerNetwork,
    route_ids: Vec<NetworkId>,
    destination: DnsName,
    protocol: GatewayTransport,
    port: u16,
    exact_sni_required: bool,
}

impl RouteTarget {
    fn resolve(&self) -> Option<Vec<SocketAddr>> {
        self.network.resolve(self.destination.as_str(), self.port)
    }

    fn binding(&self, synthetic_ipv4: Ipv4Addr, host_port: u16) -> HostnameRouteBinding {
        HostnameRouteBinding {
            route_ids: self.route_ids.clone(),
            destination_dns_name: self.destination.clone(),
            protocol: self.protocol,
            destination_port: self.port,
            synthetic_ipv4,
            host_loopback_port: host_port,
            exact_sni_required: self.exact_sni_required,
        }
    }
}

fn collect_hostname_routes(
    input: &EffectiveNetworkInput,
) -> Result<Vec<RouteTarget>, NetworkError> {
    let mut routes: BTreeMap<(DnsName, GatewayTransport, u16), RouteTarget> = BTreeMap::new();
    for route in &input.routes {
        let NetworkRoute::Transport(route) = route else {
            continue;
        };
        let destination = match &route.destination {
            Destination::DnsName { value } => value.clone(),
            Destination::HostService { .. } => {
                return Err(NetworkError::new(
                    NetworkErrorCode::RuleUnsupported,
                    "/routes/destination",
                    "host-service routes require a separately bound host service endpoint",
                    false,
                ));
            }
            Destination::Ip { .. } | Destination::Cidr { .. } => continue,
        };
        for protocol in &route.protocols {
            let protocol = match protocol {
                TransportProtocol::Tcp => GatewayTransport::Tcp,
                TransportProtocol::Udp => GatewayTransport::Udp,
            };
            for port in &route.ports {
                merge_route(
                    &mut routes,
                    route.route_id.clone(),
                    destination.clone(),
                    protocol,
                    *port,
                    false,
                );
            }
        }
    }
    let active_routes = input.codex_egress.routes();
    if active_routes.is_empty() {
        return Err(NetworkError::new(
            NetworkErrorCode::ActiveEndpointInvalid,
            "/codexEgress",
            "host policy services require exact active Codex routes",
            false,
        ));
    }
    for route in active_routes {
        if route.protocol != ManagedRouteProtocol::TlsOverTcp {
            return Err(NetworkError::new(
                NetworkErrorCode::TlsInterceptionUnsupported,
                "/codexEgress/routes",
                "active Codex routes must use pass-through TLS over TCP",
                false,
            ));
        }
        merge_route(
            &mut routes,
            route.route_id.clone(),
            route.destination_dns_name.clone(),
            GatewayTransport::Tcp,
            route.port,
            true,
        );
    }
    Ok(routes.into_values().collect())
}

fn merge_route(
    routes: &mut BTreeMap<(DnsName, GatewayTransport, u16), RouteTarget>,
    route_id: NetworkId,
    destination: DnsName,
    protocol: GatewayTransport,
    port: u16,
    exact_sni_required: bool,
) {
    let key = (destination.clone(), protocol, port);
    let route = routes.entry(key).or_insert_with(|| RouteTarget {
        network: ListenerNetwork::default(),
        route_ids: Vec::new(),
        destination,
        protocol,
        port,
        exact_sni_required: false,
    });
    route.route_ids.push(route_id);
    route.route_ids.sort();
    route.route_ids.dedup();
    route.exact_sni_required |= exact_sni_required;
}

fn synthetic_address(index: usize) -> Result<Ipv4Addr, NetworkError> {
    let ordinal = u16::try_from(index + 1)
        .ok()
        .filter(|value| *value < u16::MAX)
        .ok_or_else(|| service_error("too many hostname routes for the bounded gateway"))?;
    Ok(Ipv4Addr::new(
        198,
        18,
        u8::try_from(ordinal >> 8).expect("shifted u16 fits u8"),
        u8::try_from(ordinal & 0xff).expect("masked u16 fits u8"),
    ))
}

fn serve_tcp_route(
    listener: TcpListener,
    route: RouteTarget,
    stopping: Arc<AtomicBool>,
    connection_threads: Arc<Mutex<Vec<JoinHandle<()>>>>,
) {
    while !stopping.load(Ordering::Acquire) {
        match listener.accept() {
            Ok((stream, peer)) => {
                if !route.network.permits_peer(peer.ip()) {
                    continue;
                }
                let route = route.clone();
                let stop = Arc::clone(&stopping);
                start_connection(&connection_threads, MAX_TCP_CONNECTIONS, move || {
                    relay_tcp(stream, &route, stop, RouteTarget::resolve);
                });
            }
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(SERVICE_POLL);
            }
            Err(_) => break,
        }
    }
}

fn start_connection(
    threads: &Mutex<Vec<JoinHandle<()>>>,
    limit: usize,
    relay: impl FnOnce() + Send + 'static,
) {
    let mut threads = threads
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut index = 0;
    while index < threads.len() {
        if threads[index].is_finished() {
            let finished = threads.swap_remove(index);
            let _ = finished.join();
        } else {
            index += 1;
        }
    }
    // Reserve and start under the same lock so listeners cannot overbook.
    if threads.len() < limit
        && let Ok(thread) = thread::Builder::new().spawn(relay)
    {
        threads.push(thread);
    }
}

struct RelayStop {
    service: Arc<AtomicBool>,
    closed: AtomicBool,
}

impl RelayStop {
    fn is_stopped(&self) -> bool {
        self.service.load(Ordering::Acquire) || self.closed.load(Ordering::Acquire)
    }

    fn close(&self) {
        self.closed.store(true, Ordering::Release);
    }
}

fn relay_tcp(
    mut inbound: TcpStream,
    route: &RouteTarget,
    stopping: Arc<AtomicBool>,
    resolve: impl FnOnce(&RouteTarget) -> Option<Vec<SocketAddr>>,
) {
    let stopping = Arc::new(RelayStop {
        service: stopping,
        closed: AtomicBool::new(false),
    });
    // A receive timeout can leave a Windows socket indeterminate. Keep idle
    // connections reusable with bounded nonblocking reads and writes instead.
    if inbound.set_nonblocking(true).is_err() {
        return;
    }
    let greeting = if route.exact_sni_required {
        let Some(greeting) =
            read_initial_greeting(&mut inbound, route.destination.as_str(), true, &stopping)
        else {
            let _ = inbound.shutdown(Shutdown::Both);
            return;
        };
        Some(greeting)
    } else {
        None
    };
    let Some(upstream) = resolve(route).and_then(|addresses| {
        addresses
            .into_iter()
            .find_map(|address| TcpStream::connect_timeout(&address, CONNECT_TIMEOUT).ok())
    }) else {
        let _ = inbound.shutdown(Shutdown::Both);
        return;
    };
    if upstream.set_nonblocking(true).is_err() {
        return;
    }
    let Ok(mut inbound_reader) = inbound.try_clone() else {
        return;
    };
    let Ok(mut upstream_writer) = upstream.try_clone() else {
        return;
    };
    if stopping.is_stopped() {
        return;
    }
    let outbound_stop = Arc::clone(&stopping);
    let expected_name = route.destination.clone();
    let Ok(outbound) = thread::Builder::new().spawn(move || {
        // Connect and relay server-first data independently of the client's
        // first bytes. Hold only an actual TLS greeting before forwarding it.
        let greeting = greeting.or_else(|| {
            read_initial_greeting(
                &mut inbound_reader,
                expected_name.as_str(),
                false,
                &outbound_stop,
            )
        });
        let Some(greeting) = greeting else {
            outbound_stop.close();
            let _ = inbound_reader.shutdown(Shutdown::Both);
            let _ = upstream_writer.shutdown(Shutdown::Both);
            return;
        };
        if !write_until_stopped(&mut upstream_writer, &greeting, &outbound_stop) {
            outbound_stop.close();
            let _ = inbound_reader.shutdown(Shutdown::Both);
            let _ = upstream_writer.shutdown(Shutdown::Both);
            return;
        }
        drop(greeting);
        copy_until_stopped(&mut inbound_reader, &mut upstream_writer, &outbound_stop);
        let _ = upstream_writer.shutdown(Shutdown::Write);
    }) else {
        return;
    };
    let mut upstream_reader = upstream;
    let mut inbound_writer = inbound;
    copy_until_stopped(&mut upstream_reader, &mut inbound_writer, &stopping);
    let _ = inbound_writer.shutdown(Shutdown::Write);
    let _ = outbound.join();
}

fn copy_until_stopped(reader: &mut TcpStream, writer: &mut TcpStream, stopping: &RelayStop) {
    let mut buffer = [0_u8; 16 * 1024];
    while !stopping.is_stopped() {
        match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(length) if !write_until_stopped(writer, &buffer[..length], stopping) => {
                stopping.close();
                break;
            }
            Ok(_) => {}
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                thread::sleep(SERVICE_POLL)
            }
            Err(_) => {
                stopping.close();
                break;
            }
        }
    }
}

fn write_until_stopped(writer: &mut TcpStream, mut bytes: &[u8], stopping: &RelayStop) -> bool {
    let mut deadline = Instant::now() + IO_TIMEOUT;
    while !bytes.is_empty() && !stopping.is_stopped() {
        match writer.write(bytes) {
            Ok(0) => return false,
            Ok(length) => {
                bytes = &bytes[length..];
                deadline = Instant::now() + IO_TIMEOUT;
            }
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                if Instant::now() >= deadline {
                    return false;
                }
                thread::sleep(SERVICE_POLL);
            }
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => return false,
        }
    }
    bytes.is_empty()
}

fn serve_udp_route(
    socket: UdpSocket,
    route: RouteTarget,
    stopping: Arc<AtomicBool>,
    resolve: impl Fn(&RouteTarget) -> Option<Vec<SocketAddr>>,
) {
    let mut buffer = [0_u8; 65_507];
    while !stopping.load(Ordering::Acquire) {
        let Ok((length, client)) = socket.recv_from(&mut buffer) else {
            continue;
        };
        if !route.network.permits_peer(client.ip()) {
            continue;
        }
        let Some(upstream_address) =
            resolve(&route).and_then(|addresses| addresses.into_iter().next())
        else {
            continue;
        };
        let bind_address = if upstream_address.is_ipv4() {
            "0.0.0.0:0"
        } else {
            "[::]:0"
        };
        let Ok(upstream) = UdpSocket::bind(bind_address) else {
            continue;
        };
        let _ = upstream.set_read_timeout(Some(IO_TIMEOUT));
        if upstream.connect(upstream_address).is_err() || upstream.send(&buffer[..length]).is_err()
        {
            continue;
        }
        let Ok(response_length) = upstream.recv(&mut buffer) else {
            continue;
        };
        let _ = socket.send_to(&buffer[..response_length], client);
    }
}

fn start_resolver(
    bindings: &[HostnameRouteBinding],
    requested_port: u16,
    stopping: Arc<AtomicBool>,
    healthy: Arc<AtomicBool>,
    network: ListenerNetwork,
) -> Result<(u16, Vec<JoinHandle<()>>), NetworkError> {
    let mut answers = BTreeMap::new();
    for binding in bindings {
        match answers.insert(
            binding.destination_dns_name.as_str().to_owned(),
            binding.synthetic_ipv4,
        ) {
            Some(previous) if previous != binding.synthetic_ipv4 => {
                return Err(service_error("resolver route identity is ambiguous"));
            }
            _ => {}
        }
    }
    let tcp = TcpListener::bind((network.bind_address, requested_port))
        .map_err(|_| service_error("policy resolver could not bind loopback"))?;
    tcp.set_nonblocking(true)
        .map_err(|_| service_error("policy resolver could not become nonblocking"))?;
    let port = tcp
        .local_addr()
        .map_err(|_| service_error("policy resolver identity is unavailable"))?
        .port();
    let udp = UdpSocket::bind((network.bind_address, port))
        .map_err(|_| service_error("policy resolver UDP endpoint could not bind loopback"))?;
    udp.set_read_timeout(Some(SERVICE_POLL))
        .map_err(|_| service_error("policy resolver UDP endpoint is unavailable"))?;

    let udp_answers = answers.clone();
    let udp_stop = Arc::clone(&stopping);
    let udp_health = Arc::clone(&healthy);
    let udp_network = network.clone();
    let udp_thread = thread::spawn(move || {
        serve_dns_udp(udp, udp_answers, udp_stop, udp_network);
        udp_health.store(false, Ordering::Release);
    });
    let tcp_thread = thread::spawn(move || {
        serve_dns_tcp(tcp, answers, stopping, network);
        healthy.store(false, Ordering::Release);
    });
    Ok((port, vec![udp_thread, tcp_thread]))
}

fn serve_dns_udp(
    socket: UdpSocket,
    answers: BTreeMap<String, Ipv4Addr>,
    stopping: Arc<AtomicBool>,
    network: ListenerNetwork,
) {
    let mut request = [0_u8; MAX_DNS_MESSAGE];
    while !stopping.load(Ordering::Acquire) {
        let Ok((length, client)) = socket.recv_from(&mut request) else {
            continue;
        };
        if !network.permits_peer(client.ip()) {
            continue;
        }
        if let Some(response) = dns_response_for(&request[..length], &answers, &network) {
            let _ = socket.send_to(&response, client);
        }
    }
}

fn serve_dns_tcp(
    listener: TcpListener,
    answers: BTreeMap<String, Ipv4Addr>,
    stopping: Arc<AtomicBool>,
    network: ListenerNetwork,
) {
    while !stopping.load(Ordering::Acquire) {
        match listener.accept() {
            Ok((mut stream, peer)) => {
                if !network.permits_peer(peer.ip()) {
                    continue;
                }
                if stream.set_nonblocking(false).is_err() {
                    continue;
                }
                let _ = stream.set_read_timeout(Some(IO_TIMEOUT));
                let _ = stream.set_write_timeout(Some(IO_TIMEOUT));
                let mut length = [0_u8; 2];
                if stream.read_exact(&mut length).is_err() {
                    continue;
                }
                let length = usize::from(u16::from_be_bytes(length));
                if length == 0 || length > MAX_DNS_MESSAGE {
                    continue;
                }
                let mut request = vec![0_u8; length];
                if stream.read_exact(&mut request).is_err() {
                    continue;
                }
                if let Some(response) = dns_response_for(&request, &answers, &network) {
                    let Ok(response_length) = u16::try_from(response.len()) else {
                        continue;
                    };
                    let _ = stream.write_all(&response_length.to_be_bytes());
                    let _ = stream.write_all(&response);
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(SERVICE_POLL);
            }
            Err(_) => break,
        }
    }
}

fn dns_response_for(
    request: &[u8],
    answers: &BTreeMap<String, Ipv4Addr>,
    network: &ListenerNetwork,
) -> Option<Vec<u8>> {
    // Native DNS returns only synthetic listener addresses. The policy Pod
    // additionally preflights DNS. Both gateways recheck at connection time.
    if network.provider == NetworkProvider::KubernetesHosting {
        let (name, _) = decode_dns_name(request, 12)?;
        if answers.contains_key(&name.to_ascii_lowercase()) && network.resolve(&name, 443).is_none()
        {
            return dns_response(request, &BTreeMap::new());
        }
    }
    dns_response(request, answers)
}

fn dns_response(request: &[u8], answers: &BTreeMap<String, Ipv4Addr>) -> Option<Vec<u8>> {
    if request.len() < 12 || u16::from_be_bytes([request[4], request[5]]) != 1 {
        return None;
    }
    let (name, question_end) = decode_dns_name(request, 12)?;
    if question_end.checked_add(4)? > request.len() {
        return None;
    }
    let query_type = u16::from_be_bytes([request[question_end], request[question_end + 1]]);
    let query_class = u16::from_be_bytes([request[question_end + 2], request[question_end + 3]]);
    let question_end = question_end + 4;
    let answer = answers.get(&name.to_ascii_lowercase());
    let has_answer = query_type == 1 && query_class == 1 && answer.is_some();
    let known = answer.is_some();
    let mut response = Vec::with_capacity(question_end + usize::from(has_answer) * 16);
    response.extend_from_slice(&request[..2]);
    let flags = if known { 0x8180_u16 } else { 0x8183_u16 };
    response.extend_from_slice(&flags.to_be_bytes());
    response.extend_from_slice(&1_u16.to_be_bytes());
    response.extend_from_slice(&u16::from(has_answer).to_be_bytes());
    response.extend_from_slice(&0_u16.to_be_bytes());
    response.extend_from_slice(&0_u16.to_be_bytes());
    response.extend_from_slice(&request[12..question_end]);
    if let (true, Some(address)) = (has_answer, answer) {
        response.extend_from_slice(&[0xc0, 0x0c]);
        response.extend_from_slice(&1_u16.to_be_bytes());
        response.extend_from_slice(&1_u16.to_be_bytes());
        response.extend_from_slice(&1_u32.to_be_bytes());
        response.extend_from_slice(&4_u16.to_be_bytes());
        response.extend_from_slice(&address.octets());
    }
    Some(response)
}

fn decode_dns_name(message: &[u8], offset: usize) -> Option<(String, usize)> {
    let mut labels = Vec::new();
    let mut cursor = offset;
    while cursor < message.len() {
        let length = usize::from(message[cursor]);
        cursor += 1;
        if length == 0 {
            let name = labels.join(".");
            return (!name.is_empty()).then_some((name, cursor));
        }
        if length > 63 || cursor.checked_add(length)? > message.len() {
            return None;
        }
        let label = std::str::from_utf8(&message[cursor..cursor + length]).ok()?;
        if !label
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        {
            return None;
        }
        labels.push(label);
        cursor += length;
    }
    None
}

fn read_initial_greeting(
    stream: &mut TcpStream,
    expected: &str,
    tls_required: bool,
    stopping: &RelayStop,
) -> Option<Vec<u8>> {
    let started = Instant::now();
    let mut first = [0_u8; 1];
    while !stopping.is_stopped() && (!tls_required || started.elapsed() < CONNECT_TIMEOUT) {
        match stream.read(&mut first) {
            // An ordinary connection may half-close without sending any data.
            Ok(0) => return (!tls_required).then(Vec::new),
            Ok(_) if first[0] != 22 => return (!tls_required).then(|| first.to_vec()),
            Ok(_) => break,
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                thread::sleep(SERVICE_POLL)
            }
            Err(_) => return None,
        }
    }
    if stopping.is_stopped() || first[0] != 22 {
        return None;
    }
    let deadline = if tls_required {
        started
    } else {
        Instant::now()
    } + CONNECT_TIMEOUT;
    let mut buffer = vec![0_u8; MAX_TLS_CLIENT_HELLO];
    buffer[0] = first[0];
    let mut length = 1;
    while !stopping.is_stopped() && Instant::now() < deadline {
        match parse_client_hello_sni(&buffer[..length]) {
            TlsSni::Name(name) if name == expected => {
                buffer.truncate(length);
                return Some(buffer);
            }
            TlsSni::NotClientHello if !tls_required => {
                buffer.truncate(length);
                return Some(buffer);
            }
            TlsSni::NeedMore if length < buffer.len() => {}
            _ => return None,
        }
        match stream.read(&mut buffer[length..]) {
            Ok(0) => return None,
            Ok(read) => length += read,
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                thread::sleep(SERVICE_POLL)
            }
            Err(_) => return None,
        }
    }
    None
}

enum TlsSni<'a> {
    NeedMore,
    Name(&'a str),
    NotClientHello,
    Invalid,
}

fn parse_client_hello_sni(bytes: &[u8]) -> TlsSni<'_> {
    if bytes.len() < 5 {
        return TlsSni::NeedMore;
    }
    if bytes[0] != 22 {
        return TlsSni::Invalid;
    }
    let record_length = usize::from(u16::from_be_bytes([bytes[3], bytes[4]]));
    // Only an initial ClientHello commits an ordinary route to TLS parsing.
    // Record-version bytes cannot distinguish it: TLS receivers ignore them.
    if record_length == 0 || bytes.get(5).is_some_and(|kind| *kind != 1) {
        return TlsSni::NotClientHello;
    }
    if bytes.len() < 5 + record_length {
        return TlsSni::NeedMore;
    }
    let hello = &bytes[5..5 + record_length];
    if hello.len() < 4 {
        return TlsSni::Invalid;
    }
    let hello_length =
        (usize::from(hello[1]) << 16) | (usize::from(hello[2]) << 8) | usize::from(hello[3]);
    if hello.len() < 4 + hello_length {
        return TlsSni::NeedMore;
    }
    let hello = &hello[4..4 + hello_length];
    let mut cursor = 34;
    let Some(session_length) = hello.get(cursor).copied().map(usize::from) else {
        return TlsSni::Invalid;
    };
    cursor += 1 + session_length;
    let Some(cipher_length) = read_u16(hello, cursor).map(usize::from) else {
        return TlsSni::Invalid;
    };
    cursor += 2 + cipher_length;
    let Some(compression_length) = hello.get(cursor).copied().map(usize::from) else {
        return TlsSni::Invalid;
    };
    cursor += 1 + compression_length;
    let Some(extensions_length) = read_u16(hello, cursor).map(usize::from) else {
        return TlsSni::Invalid;
    };
    cursor += 2;
    let Some(end) = cursor.checked_add(extensions_length) else {
        return TlsSni::Invalid;
    };
    if end > hello.len() {
        return TlsSni::Invalid;
    }
    while cursor + 4 <= end {
        let extension_type = read_u16(hello, cursor).expect("bounded extension header");
        let extension_length =
            usize::from(read_u16(hello, cursor + 2).expect("bounded extension header"));
        cursor += 4;
        if cursor + extension_length > end {
            return TlsSni::Invalid;
        }
        if extension_type == 0 {
            let extension = &hello[cursor..cursor + extension_length];
            if extension.len() < 5
                || usize::from(read_u16(extension, 0).unwrap_or(0)) + 2 != extension.len()
                || extension[2] != 0
            {
                return TlsSni::Invalid;
            }
            let name_length = usize::from(read_u16(extension, 3).unwrap_or(0));
            if 5 + name_length != extension.len() {
                return TlsSni::Invalid;
            }
            return std::str::from_utf8(&extension[5..])
                .map(TlsSni::Name)
                .unwrap_or(TlsSni::Invalid);
        }
        cursor += extension_length;
    }
    TlsSni::Invalid
}

fn read_u16(bytes: &[u8], offset: usize) -> Option<u16> {
    Some(u16::from_be_bytes([
        *bytes.get(offset)?,
        *bytes.get(offset + 1)?,
    ]))
}

fn service_error(message: &'static str) -> NetworkError {
    NetworkError::new(
        NetworkErrorCode::HostPolicyServiceUnhealthy,
        "/hostPolicyServices",
        message,
        true,
    )
}

#[cfg(test)]
mod tests {
    use super::{
        GatewayTransport, RouteTarget, TlsSni, dns_response, join_finished_connections,
        parse_client_hello_sni, relay_tcp, serve_udp_route,
    };
    use crate::network_control::{DnsName, NetworkId};
    use std::{
        collections::BTreeMap,
        io::{Read, Write},
        net::{Ipv4Addr, Shutdown, TcpListener, TcpStream, UdpSocket},
        sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
            mpsc,
        },
        thread::{self, JoinHandle},
        time::{Duration, Instant},
    };

    fn recovery_policy() -> crate::network_control::NetworkPolicyPlan {
        use crate::{configuration::Digest, network_control::*};
        let origin = NetworkId::new("primary-runtime").unwrap();
        NetworkPolicyPlan {
            policy_id: NetworkId::new("service-recovery").unwrap(),
            input: EffectiveNetworkInput {
                plan_fingerprint: Digest::of_text("accepted-plan"),
                default_egress: DefaultEgress::Deny,
                routes: Vec::new(),
                dns_mode: DnsMode::HostPolicyResolverOnly,
                dns_servers: Vec::new(),
                requested_publications: Vec::new(),
                governed_origins: vec![GovernedOrigin {
                    origin_id: origin.clone(),
                    class: OriginClass::PrimaryRuntime,
                    provider: NetworkProvider::Docker,
                    ownership_id: NetworkId::new("owner-1").unwrap(),
                    control_handle: NetworkId::new("primary-container").unwrap(),
                }],
                codex_egress: CodexEgressRequirement::active(vec![ManagedCodexRoute::new(
                    NetworkId::new("model").unwrap(),
                    ManagedRoutePurpose::CodexModel,
                    DnsName::new("model.example.test").unwrap(),
                )])
                .unwrap(),
                containment_eligibility: ContainmentEligibility::new(
                    Digest::of_text("authority"),
                    std::iter::empty(),
                ),
            },
            provider: NetworkProvider::Docker,
            tls_handling: TlsHandling::EndToEndPassThrough,
            rules: vec![EnforcementRule {
                rule_id: NetworkId::new("default-deny").unwrap(),
                origin_ids: vec![origin],
                action: EnforcementAction::DenyDefault,
                route_id: None,
            }],
            private_control_ingress: Vec::new(),
            interface_inventory_digest: Digest::of_text("interfaces"),
            topology: LocalSingleContainerTopology::new(
                Digest::of_text("image"),
                RemoteAppServerTransport::Disabled,
            )
            .into(),
            listener_binding_digest: None,
            admission_gate: AdmissionGatePlan::default(),
            enforcement_placement:
                EnforcementPlacement::PrimaryNetworkNamespaceKernelWorkloadInaccessible,
            unmatched_traffic_disposition:
                UnmatchedTrafficDisposition::DenyBothDirectionsAllIpProtocols,
            origin_identity_binding: OriginIdentityBinding::ProviderObservedAntiSpoof,
            data_plane_failure_mode: DataPlaneFailureMode::DenyOrNoConnectivity,
        }
    }

    // TC-CON-NETWORK-CONTROL-001 / K35: preserve accepted boundary inputs and
    // refuse overflow before creating listeners or compiling a truncated plan.
    #[test]
    fn kubernetes_route_and_expanded_listener_bounds_preserve_every_grant() {
        use crate::{configuration::Digest, network_control::*};
        use serde_json::{Value, json};
        let schema: Value = serde_json::from_str(include_str!(
            "../../../../spec/system/interfaces/network-control/schema.json"
        ))
        .unwrap();
        let listener_limit =
            schema["$defs"]["KubernetesPolicyListenerBinding"]["properties"]["routes"]["maxItems"]
                .as_u64()
                .unwrap() as usize;
        let route_limit = schema["$defs"]["NetworkPolicyPlan"]["allOf"]
            .as_array()
            .unwrap()
            .iter()
            .find_map(|case| case.pointer("/then/properties/input/properties/routes/maxItems"))
            .unwrap()
            .as_u64()
            .unwrap() as usize;
        let route = |id: String, destination, ports, routing_mode| {
            NetworkRoute::Transport(TransportRoute {
                route_id: NetworkId::new(id).unwrap(),
                destination,
                protocols: vec![TransportProtocol::Tcp],
                ports,
                routing_mode,
            })
        };
        for count in [route_limit - 1, route_limit, route_limit + 1] {
            let mut input = recovery_policy().input;
            input.governed_origins[0].provider = NetworkProvider::KubernetesHosting;
            input.routes = (0..count)
                .map(|index| {
                    route(
                        format!("direct-{index}"),
                        Destination::Ip {
                            address: IpAddress::Ipv4 {
                                address: Ipv4Addr::new(192, 0, 2, 1),
                            },
                        },
                        vec![1000 + index as u16],
                        RoutingMode::DirectExplicitAddress,
                    )
                })
                .collect();
            let listeners = super::kubernetes_policy_routes(&input).unwrap();
            let binding = serde_json::from_value::<KubernetesPolicyListenerBinding>(json!({
                "kind":"kubernetes-policy-pod", "policyId":kubernetes_policy_id(&input).unwrap(),
                "serviceUid":"00000000-0000-0000-0000-000000000001",
                "serviceAddress":{"family":"ipv4","address":"10.43.0.5"},
                "policyPodUid":"00000000-0000-0000-0000-000000000002",
                "policyContainerId":"containerd://policy", "policyBootNonceDigest":Digest::of_text("boot"),
                "endpointInventoryDigest":Digest::of_text("endpoints"),
                "resolverServicePort":53, "resolverTargetPort":1053,
                "translationDigest":KubernetesPolicyListenerBinding::translation_digest_for(&listeners).unwrap(),
                "baselineProgramDigest":Digest::of_text("baseline"), "routes":listeners,
            })).unwrap();
            let compiled = compile_kubernetes_network_control(
                input,
                Digest::of_text("interfaces"),
                vec![],
                binding,
            );
            assert_eq!(compiled.is_ok(), count <= route_limit);
            if let Ok(compiled) = compiled {
                assert_eq!(compiled.policy.input.routes.len(), count);
                assert_eq!(compiled.policy.rules.len(), count + 1);
                compiled.policy.validate().unwrap();
            }
        }
        // One hostname expands across ports; distinct logical grants can also
        // share one physical listener. Both count toward the serialized bound.
        for shared in [false, true] {
            for count in [listener_limit - 1, listener_limit, listener_limit + 1] {
                let mut input = recovery_policy().input;
                input.governed_origins[0].provider = NetworkProvider::KubernetesHosting;
                let ordinary = count - 1; // One independent managed Codex route.
                let destination = Destination::DnsName {
                    value: DnsName::new("listener.example.test").unwrap(),
                };
                input.routes = if shared {
                    (0..ordinary)
                        .map(|index| {
                            route(
                                format!("ordinary-{index}"),
                                destination.clone(),
                                vec![443],
                                RoutingMode::HostPolicyGateway,
                            )
                        })
                        .collect()
                } else {
                    vec![route(
                        "ordinary".into(),
                        destination,
                        (1..=ordinary as u16).collect(),
                        RoutingMode::HostPolicyGateway,
                    )]
                };
                let result = super::kubernetes_policy_routes(&input);
                assert_eq!(result.is_ok(), count <= listener_limit);
                if let Ok(listeners) = result {
                    assert_eq!(listeners.len(), count);
                    let mut expected: Vec<_> = if shared {
                        (0..ordinary)
                            .map(|index| {
                                (
                                    format!("ordinary-{index}"),
                                    443,
                                    PolicyUpstreamTls::RouteDeclared,
                                )
                            })
                            .collect()
                    } else {
                        (1..=ordinary as u16)
                            .map(|port| ("ordinary".into(), port, PolicyUpstreamTls::RouteDeclared))
                            .collect()
                    };
                    expected.push(("model".into(), 443, PolicyUpstreamTls::RequiredExactSni));
                    let mut actual: Vec<_> = listeners
                        .iter()
                        .map(|listener| {
                            assert_eq!(listener.protocol, TransportProtocol::Tcp);
                            assert_eq!(listener.service_port, listener.target_port);
                            assert!(listener.service_port >= 1024);
                            (
                                listener.route_id.as_str().to_owned(),
                                listener.route_port,
                                listener.upstream_tls,
                            )
                        })
                        .collect();
                    expected.sort_by_key(|item| (item.0.clone(), item.1));
                    actual.sort_by_key(|item| (item.0.clone(), item.1));
                    assert_eq!(actual, expected);
                    let physical: std::collections::BTreeSet<_> = listeners
                        .iter()
                        .map(|listener| (listener.synthetic_address.clone(), listener.service_port))
                        .collect();
                    assert_eq!(physical.len(), if shared { 2 } else { count });
                }
            }
        }
    }

    // FR-NETWORK-CONTROL-004-HEALTH AC-4: restore the same routes; an unavailable
    // recorded endpoint cannot cause fallback or strand a partial listener.
    #[test]
    fn service_recovery_reuses_exact_endpoints_and_published_health() {
        let policy = recovery_policy();
        let mut services = super::HostPolicyServices::start(&policy).unwrap();
        let binding = services.binding().clone();
        let health = services.health_handle();
        assert!(health.is_healthy());
        services.stop_workers();
        assert!(!health.is_healthy());
        let occupied =
            TcpListener::bind((Ipv4Addr::LOCALHOST, binding.resolver_host_loopback_port)).unwrap();
        assert!(services.recover().is_err());
        assert!(!health.is_healthy());
        let released_gateway =
            TcpListener::bind((Ipv4Addr::LOCALHOST, binding.routes[0].host_loopback_port)).unwrap();
        drop(released_gateway);
        drop(occupied);
        assert!(services.recover().unwrap());
        assert!(health.is_healthy());
        assert_eq!(services.binding(), &binding);
        assert!(!services.recover().unwrap());

        let query = b"\x00\x01\x01\x00\x00\x01\x00\x00\x00\x00\x00\x00\x05model\x07example\x04test\x00\x00\x01\x00\x01";
        let endpoint = (Ipv4Addr::LOCALHOST, binding.resolver_host_loopback_port);
        let udp = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        udp.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        udp.send_to(query, endpoint).unwrap();
        let mut response = [0; 512];
        let (length, _) = udp.recv_from(&mut response).unwrap();
        assert_eq!(
            &response[length - 4..length],
            &binding.routes[0].synthetic_ipv4.octets()
        );
        let mut tcp = TcpStream::connect(endpoint).unwrap();
        tcp.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        tcp.write_all(&(query.len() as u16).to_be_bytes()).unwrap();
        tcp.write_all(query).unwrap();
        let mut length = [0; 2];
        tcp.read_exact(&mut length).unwrap();
        let mut response = vec![0; usize::from(u16::from_be_bytes(length))];
        tcp.read_exact(&mut response).unwrap();
        assert_eq!(
            &response[response.len() - 4..],
            &binding.routes[0].synthetic_ipv4.octets()
        );
        drop(tcp);
        drop(services);
        assert!(!health.is_healthy());

        // A new Controller begins unavailable, even with a previously healthy
        // binding. It publishes health only after rebinding those exact ports.
        let mut resumed = super::HostPolicyServices::resume(&policy, &binding).unwrap();
        let resumed_health = resumed.health_handle();
        assert!(!resumed_health.is_healthy());
        assert!(resumed.recover().unwrap());
        assert!(resumed_health.is_healthy());
        assert_eq!(resumed.binding(), &binding);
    }

    // TC-CON-NETWORK-CONTROL-001 / FR-NETWORK-CONTROL-002 AC-9.
    #[test]
    fn native_hostname_cannot_reach_loopback_on_start_or_restore() {
        use crate::network_control::*;

        let upstream = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        upstream.set_nonblocking(true).unwrap();
        let port = upstream.local_addr().unwrap().port();
        let mut policy = recovery_policy();
        let route_id = NetworkId::new("ordinary").unwrap();
        policy
            .input
            .routes
            .push(NetworkRoute::Transport(TransportRoute {
                route_id: route_id.clone(),
                destination: Destination::DnsName {
                    value: DnsName::new("localhost").unwrap(),
                },
                protocols: vec![TransportProtocol::Tcp],
                ports: vec![port],
                routing_mode: RoutingMode::HostPolicyGateway,
            }));
        policy.rules.push(EnforcementRule {
            rule_id: NetworkId::new("allow-ordinary").unwrap(),
            origin_ids: policy.rules[0].origin_ids.clone(),
            action: EnforcementAction::AllowRoute,
            route_id: Some(route_id.clone()),
        });

        let check_denial = |services: &HostPolicyServices| {
            let route = services
                .binding()
                .routes
                .iter()
                .find(|r| r.route_ids.contains(&route_id))
                .unwrap();
            let mut client =
                TcpStream::connect((Ipv4Addr::LOCALHOST, route.host_loopback_port)).unwrap();
            client
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            // An ordinary route dials immediately, even for a server-first protocol.
            let closed = client.read(&mut [0]);
            assert!(
                matches!(upstream.accept(), Err(error) if error.kind() == std::io::ErrorKind::WouldBlock),
                "protected listener received a connection"
            );
            assert_eq!(closed.unwrap(), 0);
            assert!(services.is_healthy());
        };
        let services = HostPolicyServices::start(&policy).unwrap();
        check_denial(&services);
        let binding = services.binding().clone();
        drop(services);
        let restored = HostPolicyServices::restore(&policy, &binding).unwrap();
        check_denial(&restored);
    }

    #[test]
    fn hostname_answers_are_checked_as_a_set_on_every_resolution() {
        let network = super::ListenerNetwork::default();
        let public_v4 = "1.1.1.1:443".parse().unwrap();
        let public_v6 = "[2606:4700:4700::1111]:443".parse().unwrap();
        let public = vec![public_v4, public_v6];
        assert_eq!(
            network.checked_targets(public.clone()),
            Some(public.clone())
        );
        assert!(network.checked_targets(Vec::new()).is_none());
        for ip in [
            "0.1.2.3",
            "127.0.0.2",
            "10.0.0.1",
            "172.31.255.254",
            "192.168.1.1",
            "100.64.0.1",
            "100.127.255.254",
            "169.254.169.254",
            "168.63.129.16",
            "198.18.0.1",
            "224.0.0.1",
            "255.255.255.255",
            "::",
            "::1",
            "fe80::1",
            "fd00:ec2::254",
            "ff02::1",
            "::ffff:127.0.0.1",
            "64:ff9b::7f00:1",
            "2002:7f00:1::1",
        ] {
            let protected = std::net::SocketAddr::new(ip.parse().unwrap(), 443);
            assert!(
                network
                    .checked_targets(vec![public_v4, protected, public_v6])
                    .is_none(),
                "{ip}"
            );
        }
        assert_eq!(network.checked_targets(public.clone()), Some(public));
    }

    #[test]
    fn cluster_targets_obey_the_inventory_and_ipv4_only_binding() {
        use crate::network_control::{CidrNetwork, IpAddress, NetworkProvider};

        let network = super::ListenerNetwork {
            provider: NetworkProvider::KubernetesHosting,
            peers: vec!["8.8.4.4".parse().unwrap()],
            protected_addresses: vec![IpAddress::parse("ipv4", "8.8.8.8").unwrap()],
            protected_cidrs: vec![
                CidrNetwork::new(IpAddress::parse("ipv4", "9.9.9.0").unwrap(), 24).unwrap(),
            ],
            ..Default::default()
        };
        let public = "1.1.1.1:443".parse().unwrap();
        let v6 = "[2606:4700:4700::1111]:443".parse().unwrap();
        assert_eq!(
            network.checked_targets(vec![v6, public]),
            Some(vec![public])
        );
        assert!(network.checked_targets(vec![v6]).is_none());
        for target in ["8.8.4.4:443", "8.8.8.8:443", "9.9.9.254:443"] {
            assert!(
                network
                    .checked_targets(vec![public, target.parse().unwrap()])
                    .is_none()
            );
        }
    }

    #[test]
    fn explicit_address_grants_do_not_become_hostname_or_host_service_grants() {
        use crate::network_control::*;

        let mut policy = recovery_policy();
        let mut route = TransportRoute {
            route_id: NetworkId::new("explicit").unwrap(),
            destination: Destination::Ip {
                address: IpAddress::parse("ipv4", "10.0.0.7").unwrap(),
            },
            protocols: vec![TransportProtocol::Tcp],
            ports: vec![8080],
            routing_mode: RoutingMode::DirectExplicitAddress,
        };
        route.validate().unwrap();
        policy
            .input
            .routes
            .push(NetworkRoute::Transport(route.clone()));
        let services = HostPolicyServices::start(&policy).unwrap();
        assert_eq!(services.binding().routes.len(), 1);
        assert_eq!(
            services.binding().routes[0].destination_dns_name.as_str(),
            "model.example.test"
        );
        route.destination = Destination::HostService {
            value: NetworkId::new("unbound").unwrap(),
        };
        route.routing_mode = RoutingMode::HostPolicyGateway;
        policy.input.routes[0] = NetworkRoute::Transport(route);
        assert!(
            matches!(HostPolicyServices::start(&policy), Err(error) if error.code == NetworkErrorCode::RuleUnsupported)
        );
    }

    // Transport tests supply a local socket after resolution. Production
    // listeners always use RouteTarget::resolve, including on restoration.
    struct TcpRelay {
        client: TcpStream,
        upstream: TcpListener,
        stopping: Arc<AtomicBool>,
        worker: Option<JoinHandle<()>>,
    }

    impl TcpRelay {
        fn start(tls_required: bool) -> Self {
            let upstream = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
            let target = upstream.local_addr().unwrap();
            upstream.set_nonblocking(true).unwrap();
            let gateway = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
            let client = TcpStream::connect(gateway.local_addr().unwrap()).unwrap();
            client
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            let route = RouteTarget {
                network: super::ListenerNetwork::default(),
                route_ids: vec![NetworkId::new("test-route").unwrap()],
                destination: DnsName::new("localhost").unwrap(),
                protocol: GatewayTransport::Tcp,
                port: upstream.local_addr().unwrap().port(),
                exact_sni_required: tls_required,
            };
            let stopping = Arc::new(AtomicBool::new(false));
            let stop = Arc::clone(&stopping);
            let worker = thread::spawn(move || {
                relay_tcp(gateway.accept().unwrap().0, &route, stop, |_| {
                    Some(vec![target])
                });
            });
            Self {
                client,
                upstream,
                stopping,
                worker: Some(worker),
            }
        }

        fn accept(&self) -> TcpStream {
            let started = Instant::now();
            loop {
                match self.upstream.accept() {
                    Ok((stream, _)) => {
                        stream.set_nonblocking(false).unwrap();
                        stream
                            .set_read_timeout(Some(Duration::from_secs(2)))
                            .unwrap();
                        return stream;
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        assert!(
                            started.elapsed() < Duration::from_secs(2),
                            "gateway did not connect"
                        );
                        thread::sleep(Duration::from_millis(1));
                    }
                    Err(error) => panic!("upstream accept failed: {error}"),
                }
            }
        }
    }

    impl Drop for TcpRelay {
        fn drop(&mut self) {
            self.stopping.store(true, Ordering::Release);
            let _ = self.client.shutdown(Shutdown::Both);
            self.worker.take().unwrap().join().unwrap();
        }
    }

    fn client_hello(name: &str) -> Vec<u8> {
        let length = u16::try_from(name.len()).unwrap();
        let mut server_name = (length + 3).to_be_bytes().to_vec();
        server_name.push(0);
        server_name.extend_from_slice(&length.to_be_bytes());
        server_name.extend_from_slice(name.as_bytes());
        let mut extensions = vec![0, 0];
        extensions.extend_from_slice(&u16::try_from(server_name.len()).unwrap().to_be_bytes());
        extensions.extend_from_slice(&server_name);
        let mut hello = vec![3, 3];
        hello.extend_from_slice(&[0; 32]);
        hello.extend_from_slice(&[0, 0, 2, 0x13, 1, 1, 0]);
        hello.extend_from_slice(&u16::try_from(extensions.len()).unwrap().to_be_bytes());
        hello.extend_from_slice(&extensions);
        let mut handshake = vec![1];
        handshake.extend_from_slice(&u32::try_from(hello.len()).unwrap().to_be_bytes()[1..]);
        handshake.extend_from_slice(&hello);
        let mut record = vec![22, 3, 1];
        record.extend_from_slice(&u16::try_from(handshake.len()).unwrap().to_be_bytes());
        record.extend_from_slice(&handshake);
        record
    }

    // FR-NETWORK-CONTROL-002-EGRESS AC-11 / TC-ACC-NETWORK-CONTROL-001.
    #[test]
    fn ordinary_route_relays_server_first_and_one_byte_plaintext_without_a_greeting() {
        let mut relay = TcpRelay::start(false);
        let mut upstream = relay.accept();
        upstream.write_all(b"SSH-2.0-test\r\n").unwrap();
        let mut banner = [0; 14];
        relay.client.read_exact(&mut banner).unwrap();
        assert_eq!(&banner, b"SSH-2.0-test\r\n");
        relay.client.write_all(b"x").unwrap();
        let mut reply = [0; 1];
        upstream.read_exact(&mut reply).unwrap();
        assert_eq!(&reply, b"x");
    }

    #[test]
    fn ordinary_route_relays_non_tls_binary_data_in_both_directions() {
        for payload in [b"\x16PL\0\0plain", b"\x16\x03\x03\0\x05plain"] {
            let mut relay = TcpRelay::start(false);
            let mut upstream = relay.accept();
            relay.client.write_all(payload).unwrap();
            let mut received = [0; 10];
            upstream.read_exact(&mut received).unwrap();
            assert_eq!(&received, payload);
            upstream.write_all(b"binary-ok").unwrap();
            let mut response = [0; 9];
            relay.client.read_exact(&mut response).unwrap();
            assert_eq!(&response, b"binary-ok");
        }
    }

    #[test]
    fn ordinary_route_rejects_a_malformed_client_hello() {
        let mut relay = TcpRelay::start(false);
        let mut upstream = relay.accept();
        relay.client.write_all(b"\x16PL\0\x04\x01\0\0\0").unwrap();
        assert_eq!(upstream.read(&mut [0; 1]).unwrap(), 0);
    }

    #[test]
    fn ordinary_route_preserves_backpressure_and_half_close() {
        let mut relay = TcpRelay::start(false);
        let mut upstream = relay.accept();
        let mut client_writer = relay.client.try_clone().unwrap();
        client_writer
            .set_write_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        upstream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        let producer = thread::spawn(move || {
            client_writer
                .write_all(&vec![0x5a; 8 * 1024 * 1024])
                .unwrap();
            client_writer.shutdown(Shutdown::Write).unwrap();
        });
        // Leave the receiver idle while the sender fills the bounded buffers.
        thread::sleep(Duration::from_millis(80));
        let mut chunk = [0; 64 * 1024];
        for _ in 0..128 {
            upstream.read_exact(&mut chunk).unwrap();
            assert!(chunk.iter().all(|byte| *byte == 0x5a));
        }
        producer.join().unwrap();
        assert_eq!(upstream.read(&mut [0; 1]).unwrap(), 0);
        upstream.write_all(b"complete").unwrap();
        upstream.shutdown(Shutdown::Write).unwrap();
        let mut response = [0; 8];
        relay.client.read_exact(&mut response).unwrap();
        assert_eq!(&response, b"complete");
    }

    #[test]
    fn ordinary_route_checks_a_fragmented_tls_greeting_before_forwarding_it() {
        for (name, version) in [
            ("localhost", [3, 1]),
            ("another.example.test", [3, 1]),
            ("localhost", *b"PL"),
            ("another.example.test", *b"PL"),
        ] {
            let mut relay = TcpRelay::start(false);
            let mut upstream = relay.accept();
            let mut greeting = client_hello(name);
            greeting[1..3].copy_from_slice(&version);
            relay.client.write_all(&greeting[..1]).unwrap();
            upstream.set_nonblocking(true).unwrap();
            let partial_deadline = Instant::now() + Duration::from_millis(80);
            while Instant::now() < partial_deadline {
                assert_eq!(
                    upstream.read(&mut [0; 1]).unwrap_err().kind(),
                    std::io::ErrorKind::WouldBlock,
                );
                thread::sleep(Duration::from_millis(1));
            }
            upstream.set_nonblocking(false).unwrap();
            relay.client.write_all(&greeting[1..]).unwrap();
            if name == "localhost" {
                let mut observed = vec![0; greeting.len()];
                upstream.read_exact(&mut observed).unwrap_or_else(|error| {
                    panic!(
                        "matching TLS greeting was not relayed: {error}; worker finished: {}",
                        relay.worker.as_ref().unwrap().is_finished(),
                    )
                });
                assert_eq!(observed, greeting);
            } else {
                assert_eq!(upstream.read(&mut [0; 1]).unwrap_or_else(|error| {
                    panic!("wrong TLS greeting connection was not closed: {error}; worker finished: {}", relay.worker.as_ref().unwrap().is_finished())
                }), 0);
            }
        }
    }

    #[test]
    fn managed_route_requires_tls_with_the_exact_name() {
        for greeting in [
            b"GET / HTTP/1.1\r\n\r\n".to_vec(),
            b"\x16PL\0\0plain".to_vec(),
            client_hello("another.example.test"),
        ] {
            let mut relay = TcpRelay::start(true);
            relay.client.write_all(&greeting).unwrap();
            let result = relay.client.read(&mut [0; 1]);
            assert!(
                matches!(result, Ok(0))
                    || result
                        .is_err_and(|error| error.kind() == std::io::ErrorKind::ConnectionReset)
            );
            assert_eq!(
                relay.upstream.accept().unwrap_err().kind(),
                std::io::ErrorKind::WouldBlock
            );
        }
        let mut relay = TcpRelay::start(true);
        let greeting = client_hello("localhost");
        relay.client.write_all(&greeting).unwrap();
        let mut upstream = relay.accept();
        let mut observed = vec![0; greeting.len()];
        upstream.read_exact(&mut observed).unwrap();
        assert_eq!(observed, greeting);
    }

    #[test]
    fn ordinary_udp_route_relays_opaque_datagrams() {
        let upstream = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let target = upstream.local_addr().unwrap();
        upstream
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let gateway = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        gateway
            .set_read_timeout(Some(Duration::from_millis(20)))
            .unwrap();
        let address = gateway.local_addr().unwrap();
        let route = RouteTarget {
            network: super::ListenerNetwork::default(),
            route_ids: vec![NetworkId::new("udp-route").unwrap()],
            destination: DnsName::new("localhost").unwrap(),
            protocol: GatewayTransport::Udp,
            port: upstream.local_addr().unwrap().port(),
            exact_sni_required: false,
        };
        let stopping = Arc::new(AtomicBool::new(false));
        let stop = Arc::clone(&stopping);
        let worker =
            thread::spawn(move || serve_udp_route(gateway, route, stop, |_| Some(vec![target])));
        let client = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        client
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        client.send_to(b"\x16plain-datagram", address).unwrap();
        let mut buffer = [0; 64];
        let (length, sender) = upstream.recv_from(&mut buffer).unwrap();
        assert_eq!(&buffer[..length], b"\x16plain-datagram");
        upstream.send_to(b"reply", sender).unwrap();
        let length = client.recv(&mut buffer).unwrap();
        assert_eq!(&buffer[..length], b"reply");
        stopping.store(true, Ordering::Release);
        worker.join().unwrap();
    }

    #[test]
    fn resolver_returns_only_exact_compiled_names() {
        let query = [
            0x12, 0x34, 0x01, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x03, b'a',
            b'p', b'i', 0x07, b'e', b'x', b'a', b'm', b'p', b'l', b'e', 0x04, b't', b'e', b's',
            b't', 0x00, 0x00, 0x01, 0x00, 0x01,
        ];
        let answers =
            BTreeMap::from([("api.example.test".to_owned(), Ipv4Addr::new(198, 18, 0, 1))]);
        let response = dns_response(&query, &answers).unwrap();
        assert_eq!(&response[6..8], &[0, 1]);
        assert_eq!(&response[response.len() - 4..], &[198, 18, 0, 1]);

        let mut unknown = query;
        unknown[13] = b'x';
        let response = dns_response(&unknown, &answers).unwrap();
        assert_eq!(response[3] & 0x0f, 3);
        assert_eq!(&response[6..8], &[0, 0]);
    }

    #[test]
    fn non_tls_input_cannot_enter_an_exact_sni_route() {
        assert!(matches!(parse_client_hello_sni(b"GET /"), TlsSni::Invalid));
    }

    #[test]
    fn shared_gateway_capacity_rejects_excess_work_and_reuses_finished_slots() {
        let workers = std::sync::Mutex::new(Vec::new());
        let (release, wait) = mpsc::channel();
        super::start_connection(&workers, 1, move || wait.recv().unwrap());
        let (send, receive) = mpsc::channel();
        let excess = send.clone();
        super::start_connection(&workers, 1, move || excess.send(false).unwrap());
        assert_eq!(workers.lock().unwrap().len(), 1);
        release.send(()).unwrap();
        let deadline = Instant::now() + Duration::from_secs(3);
        while !workers.lock().unwrap()[0].is_finished() {
            assert!(Instant::now() < deadline);
            thread::yield_now();
        }
        super::start_connection(&workers, 1, move || send.send(true).unwrap());
        assert!(receive.recv_timeout(Duration::from_secs(3)).unwrap());
        assert!(receive.recv().is_err());
    }

    #[test]
    fn shutdown_does_not_wait_for_a_blocked_connection_worker() {
        let (started_tx, started_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let (finished_tx, finished_rx) = mpsc::channel();
        let worker = thread::spawn(move || {
            started_tx.send(()).unwrap();
            let _ = release_rx.recv_timeout(Duration::from_secs(2));
            finished_tx.send(()).unwrap();
        });
        started_rx.recv_timeout(Duration::from_secs(1)).unwrap();

        let mut connections = vec![worker];
        join_finished_connections(&mut connections);
        assert!(connections.is_empty());

        release_tx.send(()).unwrap();
        finished_rx.recv_timeout(Duration::from_secs(1)).unwrap();
    }
}
