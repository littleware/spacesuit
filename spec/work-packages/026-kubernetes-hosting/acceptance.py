#!/usr/bin/env python3
"""WP-026 executable specification checks and bounded live command subchecks.

This is test tooling, not a product runtime. Live checks require the future
WP-026 implementation and explicit disposable-fixture selection. All procedures,
including real clients and administration, run automatically on local k3d.
"""
from __future__ import annotations

import argparse
import ast
import copy
import hashlib
import ipaddress
import json
import os
from pathlib import Path
import re
import queue
import signal
import subprocess
import sys
import time
import threading
import uuid

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[2]
CONTRACT = REPO / "spec/system/interfaces/backend-kubernetes"
PORTABLE = ("K04", "K05", "K07", "K11", "K30")
OUTPUT_LIMIT = 4 * 1024 * 1024


class Blocked(Exception):
    pass


def require(condition, message):
    if not condition:
        raise AssertionError(message)


def load(path):
    raw = Path(path).read_bytes()
    require(len(raw) <= 2 * 1024 * 1024, "input exceeds test-tool bound")
    return json.loads(raw)


def semantic(document):
    if document.get("kind") == "cluster-pvc":
        parts = document["relativePath"].split("/")
        require(all(p not in ("", ".", "..") for p in parts), "unsafe source")
        require("\\" not in document["relativePath"], "nonportable source")
    if "systemNamespace" in document:
        namespaces = [document["systemNamespace"], document["workloadNamespace"]]
        if "networkEngine" in document:
            namespaces.append(document["networkEngine"]["namespace"])
        require(len({n["name"] for n in namespaces}) == len(namespaces) ==
                len({n["uid"] for n in namespaces}), "namespace authorities overlap")
    if "quotas" in document:
        q = document["quotas"]
        require(q["maxRunningEnvironments"] <= q["maxEnvironments"], "invalid quotas")
        resources = list(document["resources"].values()) + [
            document["networkEngine"][key] for key in ("resources", "policyResources")]
        for item in resources:
            require(item["cpuRequestMilli"] <= item["cpuLimitMilli"], "CPU request exceeds limit")
            require(item["memoryRequestMiB"] <= item["memoryLimitMiB"], "memory request exceeds limit")
        for key in ("podCidrs", "serviceCidrs", "nodeInfrastructureCidrs"):
            for value in document["network"][key]:
                require(ipaddress.ip_network(value["address"] + "/" + str(value["prefixLength"])).version == 4,
                        "unsupported IP family or noncanonical network")
        for key in ("dnsServiceIps", "apiEndpointIps", "metadataIps"):
            for value in document["network"][key]:
                require(ipaddress.ip_address(value["address"]).version == 4, "unsupported IP family")
    if "physical" in document:
        physical = document["physical"]
        target = physical["network"]["binding"]["target"]
        primary = physical["primary"]
        require(target["runtimeId"] == document["runtimeId"] and
                target["workloadNamespaceUid"] == document["namespace"]["uid"], "wrong physical runtime")
        require(all(physical[k] == target[k] for k in
                    ("podUid", "containerId", "nodeName", "restartCount")), "wrong physical execution")
        require(all(primary[k] == target[k] for k in
                    ("podUid", "containerId", "admissionNonceDigest", "supervisorIdentityDigest")),
                "primary observation differs from network target")
        require(all(p["runtimeArtifactDigest"] == physical["runtimeArtifactDigest"]
                    for p in primary["appServerProcesses"]), "wrong active runtime artifact")
        require(len({c["claimUid"] for c in physical["storage"]}) == 2 and
                len({c["volumeUid"] for c in physical["storage"]}) == 2, "data scopes share storage")


def validator(contract="backend-kubernetes"):
    try:
        from jsonschema import Draft202012Validator, FormatChecker
        from referencing import Registry, Resource
    except ImportError as error:
        raise Blocked("Use the repository specification tooling Python environment with jsonschema") from error
    schemas = {}
    for name in ("backend-kubernetes", "backend-docker", "network-control", "host-control", "configuration-policy", "projections"):
        schema = load(CONTRACT.parent / name / "schema.json")
        Draft202012Validator.check_schema(schema)
        schemas[name] = schema
    registry = Registry().with_resources((s["$id"], Resource.from_contents(s)) for s in schemas.values())
    runtime = load(CONTRACT.parent / "host-control/runtime-controller.schema.json")
    Draft202012Validator.check_schema(runtime)
    registry = registry.with_resource(runtime["$id"], Resource.from_contents(runtime))
    return Draft202012Validator(schemas[contract], registry=registry, format_checker=FormatChecker())


def network_checks(v):
    bundle = load(CONTRACT / "strong-example.json")
    nv = validator("network-control")
    def selected(name):
        return v if name.startswith(("NetworkEngine", "PolicyService", "PrimaryProcess")) else nv
    for name, document in bundle.items():
        if name == "description":
            continue
        check = selected(name)
        errors = list(check.evolve(schema={"$ref": check.schema["$id"] + "#/$defs/" + name}).iter_errors(document))
        require(not errors, "network example rejected: " + name +
                (" at " + "/".join(map(str, errors[0].absolute_path)) if errors else ""))
    require(nv.schema["$defs"]["KubernetesNetworkTarget"]["properties"]["runtimeId"] ==
            v.schema["$defs"]["Id"], "network runtime identity contract drift")
    # Exercise current input and authority boundaries, including read-back proof.
    negatives = [
        ("NetworkPolicyPlan", ("input", "defaultEgress"), "allow"),
        ("NetworkPolicyPlan", ("admissionGate", "initialState"), "open"),
        ("NetworkPolicyPlan", ("topology", "networkEngineControl"), "public-http"),
        ("GatewayPlan", ("genericForwardProxy",), True),
        ("GatewayPlan", ("injectsTrustAnchor",), True),
        ("GatewayPlan", ("listenerBinding", "resolverTargetPort"), 53),
        ("NetworkReceipt", ("kubernetes", "programState"), "unverifiable"),
        ("NetworkReceipt", ("kubernetes", "programDisposition"), "absent"),
        ("NetworkReceipt", ("kubernetes", "policyServices"), "unavailable"),
        ("NetworkReceipt", ("kubernetes", "freshForMilliseconds"), 2001),
        ("NetworkReceipt", ("kubernetes", "programDigest"), None),
        ("NetworkReceipt", ("kubernetes", "listenerBindingDigest"), None),
        ("BaselineIsolationPlan", ("containmentClaim",), "verified"),
        ("NetworkEngineRequest", ("operation",), "shell"),
        ("NetworkEngineRequest", ("command",), ["arbitrary"]),
        ("NetworkEngineRequest", ("engine", "namespaceUid"), "unbound"),
        ("NetworkEngineResponse", ("results", 0, "observation", "programDigest"), None),
        ("PrimaryProcessObservation", ("appServerProcesses", 0, "pid"), 0),
    ]
    for name, path, value in negatives:
        doc = copy.deepcopy(bundle[name])
        leaf = doc
        for key in path[:-1]:
            leaf = leaf[key]
        leaf[path[-1]] = value
        check = selected(name)
        require(not check.evolve(schema={"$ref": check.schema["$id"] + "#/$defs/" + name}).is_valid(doc),
                "network boundary mutation accepted: " + name + " " + str(path))
    request = copy.deepcopy(bundle["NetworkEngineRequest"])
    target = request.pop("desired")[0]["target"]
    request.update(operation="inspect", targets=[target])
    require(v.is_valid(request), "bound read-only inspection rejected")
    request["desired"] = bundle["NetworkEngineRequest"]["desired"]
    require(not v.is_valid(request), "inspection accepted mutation authority")
    request.pop("desired")
    request.pop("targets")
    request.update(operation="remove", quiesced=[{"target": target, "termination": "confirmed",
                   "terminationEvidenceDigest": "sha256:" + "1" * 64}])
    require(v.is_valid(request), "quiesced removal rejected")
    request["quiesced"][0]["termination"] = "unknown"
    require(not v.is_valid(request), "uncertain termination permitted protection removal")
    unavailable = copy.deepcopy(bundle["NetworkEngineResponse"])
    unavailable["results"] = [{"target": target, "state": "unverifiable"}]
    require(v.is_valid(unavailable), "uncertainty requires invented evidence")
    network_semantic(bundle)
    for name, path, value in (
        ("GatewayPlan", ("listenerBinding", "policyPodUid"), "00000099-0099-4099-8099-000000000099"),
        ("GatewayPlan", ("listenerBinding", "routes", 0, "routePort"), 8443),
        ("GatewayPlan", ("listenerBinding", "routes", 0, "routeId"), "undeclared"),
        ("PolicyServiceConfiguration", ("input", "routes"), []),
        ("NetworkEngineResponse", ("engine", "incarnationDigest"), "sha256:" + "9" * 64),
    ):
        candidate = copy.deepcopy(bundle)
        leaf = candidate[name]
        for key in path[:-1]:
            leaf = leaf[key]
        leaf[path[-1]] = value
        try:
            network_semantic(candidate)
        except AssertionError:
            continue
        raise AssertionError("cross-binding authority mismatch accepted")
    return len(negatives) + 7


def network_semantic(bundle):
    plan = bundle["NetworkPolicyPlan"]
    listeners = bundle["GatewayPlan"]["listenerBinding"]
    service = bundle["PolicyServiceConfiguration"]
    observation = bundle["NetworkReceipt"]["kubernetes"]
    request, response = bundle["NetworkEngineRequest"], bundle["NetworkEngineResponse"]
    desired, result = request["desired"][0], response["results"][0]
    require(desired["expectedProgramDigest"] == bundle["NetworkReceipt"]["observedRuleDigest"] ==
            observation["programDigest"] == result["observation"]["programDigest"], "program digest differs")
    require(request["engine"] == response["engine"] == bundle["NetworkEngineHello"]["engine"] ==
            observation["binding"]["engine"], "engine incarnation differs")
    require(desired["target"] == result["target"] == observation["binding"]["target"], "target differs")
    require(desired["plan"]["policy"] == plan and desired["plan"]["gateway"]["listenerBinding"] == listeners ==
            observation["binding"]["policy"], "bound plan or listener differs")
    require(plan["policyId"] == listeners["policyId"] == service["policyId"], "policy identities differ")
    require(plan["input"] == service["input"], "policy service changed route intent")
    require(listeners["routes"] == service["routes"], "policy listener maps differ")
    require(service["allowedPeerAddresses"] == desired["target"]["podAddresses"], "source binding differs")
    expected = {(r["routeId"], protocol, port) for r in plan["input"]["routes"]
                if r["routingMode"] == "host-policy-gateway"
                for protocol in r["protocols"] for port in r["ports"]}
    actual = [(r["routeId"], r["protocol"], r["routePort"]) for r in listeners["routes"]]
    require(len(actual) == len(set(actual)) and set(actual) == expected,
            "listener map omits, duplicates or broadens a route")


def label_value(identity):
    if len(identity) <= 63 and re.fullmatch(r"[A-Za-z0-9](?:[A-Za-z0-9._-]*[A-Za-z0-9])?", identity):
        return identity
    return "h-" + hashlib.sha256(identity.encode("utf-8")).hexdigest()[:32]


def readiness_checks(v, examples):
    ready = next(d for d in examples["valid"] if d.get("applicationReady"))
    mutations = [
        (("engine",), {"grant": "host-selected-backend", "endpointKind": "environment-private-rootless",
                        "state": "ready", "workspaceShared": True, "cacheDurability": "replaceable"}),
        (("security", "uid"), 0),
        (("security", "boundingCapabilities"), ["NET_ADMIN"]),
        (("security", "noNewPrivileges"), False),
        (("security", "runtimeArtifactsReadOnly"), False),
        (("network", "policyServices"), "unavailable"),
        (("storage", 1, "scope"), "workspace"),
        (("primary", "complete"), False),
        (("primary", "appServerProcesses"), []),
        (("storage", 0, "writerState"), "unknown"),
    ]
    for path, value in mutations:
        doc = copy.deepcopy(ready)
        leaf = doc["physical"]
        for key in path[:-1]:
            leaf = leaf[key]
        leaf[path[-1]] = value
        require(not v.is_valid(doc), "unsafe readiness accepted: " + str(path))
    for path, value in (
        (("primary", "podUid"), "00000099-0000-4000-8000-000000000000"),
        (("storage", 1, "claimUid"), ready["physical"]["storage"][0]["claimUid"]),
    ):
        doc = copy.deepcopy(ready)
        leaf = doc["physical"]
        for key in path[:-1]:
            leaf = leaf[key]
        leaf[path[-1]] = value
        require(v.is_valid(doc), "cross-binding vector must be structurally valid")
        try:
            semantic(doc)
        except AssertionError:
            continue
        raise AssertionError("mismatched physical evidence accepted")
    owner = validator("host-control")
    context = owner.evolve(schema={"$ref": owner.schema["$id"] + "#/$defs/OwnerExecutionContext"})
    require(context.is_valid({}), "default Docker context rejected")
    selected = {"runtimeProfileFile": "/private/qa-profile.json",
                "projectSource": {"kind": "registered", "projectId": "qa-project"}}
    require(context.is_valid(selected), "explicit registered selection rejected")
    for invalid in (
        {**selected, "runtimeProfileFile": "relative-profile.json"},
        {**selected, "projectSource": {**selected["projectSource"], "projectFile": "injected"}},
        {**selected, "apiVerb": "arbitrary"},
    ):
        require(not context.is_valid(invalid), "owner context broadened authority")
    degraded = {"state": "degraded", "provider": "kubernetes-hosting",
                "planFingerprint": "sha256:" + "8" * 64, "observedAt": "2026-10-08T00:00:00Z",
                "gates": {k: "closed" for k in ("starts", "attachments", "credentials")},
                "cause": "engine-unavailable", "continuationBasis": "previously-admitted-kernel-policy",
                "lastVerifiedObservation": ready["physical"]["network"],
                "origins": [{"originId": "qa-primary", "state": "unverified"}]}
    check = owner.evolve(schema={"$ref": owner.schema["$id"] + "#/$defs/KubernetesDegradedEnforcementState"})
    require(check.is_valid(degraded), "truthful observation-loss state rejected")
    for invalid in (
        {**degraded, "gates": {**degraded["gates"], "starts": "open"}},
        {**degraded, "cause": "observed-program-drift"},
        {**degraded, "currentVerifiedObservation": ready["physical"]["network"]},
    ):
        require(not check.is_valid(invalid), "degraded state permitted unsafe admission or fresh proof")
    inventory = {"schema": "spacesuit.list/v3", "provider": "kubernetes", "runtimeId": "kube-acceptance",
                 "scope": "global", "projects": [{"projectId": "qa-project", "environments": [{
                     "planFingerprint": "sha256:" + "8" * 64, "authenticationSourceVersion": None,
                     "environmentInstance": "qa-wp026", "providerObservation": ready["physical"],
                     "environment": {"runtimeId": "kube-acceptance", "projectId": "qa-project",
                                     "environmentId": "qa-environment", "profileId": "qa-profile",
                                     "profileGeneration": 1, "environmentGeneration": 1,
                                     "appServerProcessGeneration": 1, "running": True,
                                     "restartSupported": True}}]}]}
    check = owner.evolve(schema={"$ref": owner.schema["$id"] + "#/$defs/KubernetesListReport"})
    require(check.is_valid(inventory), "typed Kubernetes inventory rejected")
    require(not check.is_valid({**inventory, "schema": "spacesuit.list/v2"}), "new fields mislabeled as list/v2")
    require(not check.is_valid({**inventory, "apiToken": "synthetic"}), "inventory accepted credential authority")
    return len(mutations) + 10


def provider_conformance_checks(examples):
    host, docker = validator("host-control"), validator("backend-docker")
    names = ("Id", "Digest", "Timestamp", "Semver", "OwnershipProof", "ResourceReceipt",
             "ProviderComponentPlanBinding", "ProviderError", "ProviderRequestEnvelope",
             "ProviderResponseEnvelope")
    common = {name: host.schema["$defs"][name] for name in names}
    require(common == {name: docker.schema["$defs"][name] for name in names},
            "shared Docker provider definitions differ")
    # This schema projection has ASCII keys and no floating-point numbers.
    fingerprint = "sha256:" + hashlib.sha256(json.dumps(
        common, sort_keys=True, separators=(",", ":"), ensure_ascii=False).encode("utf-8")).hexdigest()
    for bundle in (host, docker):
        require(bundle.schema["$defs"]["ProviderEnvelopeConformanceFingerprint"]["const"] == fingerprint,
                "declared provider fingerprint differs from definitions")
    components = common["ProviderComponentPlanBinding"]["properties"]["component"]["enum"]
    planned = validator("configuration-policy").schema["$defs"]["ComponentPlan"]["properties"]["component"]["enum"]
    require(components == planned and "radio" in components, "provider omits a shared plan component")
    request = copy.deepcopy(next(item["envelope"] for item in examples["valid"]
                                 if item.get("envelope", {}).get("kind") == "create"))
    request["componentPlans"].append({"component": "radio", "interfaceId": "IFC-RADIO-PROVIDER-001",
                                      "contractVersion": "1.0.0", "planDigest": "sha256:" + "9" * 64})
    for bundle, definition, provider in ((host, "KubernetesProviderRequestEnvelope", "kubernetes"),
                                          (host, "ProviderRequestEnvelope", "docker"),
                                          (docker, "ProviderRequestEnvelope", "docker")):
        selected = copy.deepcopy(request)
        if provider == "docker":
            selected.update(schema="spacesuit.provider-request/v1", contractVersion="1.0.0",
                            provider="docker", providerContractVersion="5.0.0",
                            conformanceFingerprint=fingerprint)
        check = bundle.evolve(schema={"$ref": "#/$defs/" + definition})
        require(check.is_valid(selected), "Radio-bearing provider request rejected")
        require(not check.is_valid({**selected, "conformanceFingerprint": "sha256:" + "f" * 64}),
                "mismatched provider fingerprint accepted")
        selected["componentPlans"][-1]["component"] = "unknown-component"
        require(not check.is_valid(selected), "unknown plan component accepted")
    return {"shared_definitions": len(names), "radio_request_readers": 3, "rejections": 6}


def check():
    v = validator()
    examples = load(CONTRACT / "examples.json")
    shared = load(REPO / "spec/system/interfaces/host-control/runtime-controller.schema.json")["$defs"]
    for local, existing in (("Id", "id"), ("Session", "environmentInstanceId")):
        require(v.schema["$defs"][local] == shared[existing], "logical identity contract drift")
    for item in examples["identityCases"]:
        identity = v.evolve(schema={"$ref": "#/$defs/" + item["type"]})
        require(identity.is_valid(item["value"]) == item["valid"], "identity boundary mismatch")
        if "label" in item:
            require(label_value(item["value"]) == item["label"], "label encoding mismatch")
    for item in examples["valid"]:
        require(v.is_valid(item), "valid schema fixture rejected")
        semantic(item)
    for item in examples["invalid"]:
        require(not v.is_valid(item), "an authority/path rejection example was accepted")
    for item in examples.get("invalidSemantic", []):
        require(v.is_valid(item), "semantic fixture must be structurally valid")
        try:
            semantic(item)
        except (AssertionError, ValueError):
            continue
        raise AssertionError("an invalid semantic example was accepted")
    network_rejections = network_checks(v)
    readiness_rejections = readiness_checks(v, examples)
    conformance = provider_conformance_checks(examples)
    catalog = load(HERE / "scenarios.json")
    require(catalog["execution"] == "automated" and catalog["cluster"] == "local-k3d"
            and catalog["manualAcceptance"] is False, "wrong acceptance execution policy")
    scenarios = catalog["scenarios"]
    require([s["id"] for s in scenarios] == [f"K{i:02d}" for i in range(1, 36)], "catalog incomplete")
    runbook = (HERE / "acceptance.md").read_text(encoding="utf-8")
    for item in scenarios:
        require(item["required"] is True, "required scenario was weakened")
        require(item["automation"] in ("command", "agent-client"), "missing automation path")
        require(f'id="{item["id"].lower()}"' in runbook, "missing executable procedure")
        matches = list((REPO / "spec/modules/backend-kubernetes/testcases").rglob(item["testcase"] + ".md"))
        require(len(matches) == 1, "testcase trace missing or duplicated")
    ast.parse(Path(__file__).read_text(encoding="utf-8"))
    command_checks()
    print(json.dumps({"scope": "specification-only", "verdict": "PASS",
                      "valid_examples": len(examples["valid"]),
                      "rejected_examples": len(examples["invalid"]) + len(examples.get("invalidSemantic", [])),
                      "identity_cases": len(examples["identityCases"]),
                      "network_boundary_rejections": network_rejections,
                      "readiness_authority_rejections": readiness_rejections,
                      "provider_conformance": conformance,
                      "required_scenarios": len(scenarios), "live_cases_run": 0}))


def command(argv, *, stdin=None, timeout=120, expect=0):
    data = None if stdin is None else stdin.encode("utf-8")
    require(data is None or len(data) <= OUTPUT_LIMIT, "command input exceeds bound")
    try:
        proc = subprocess.Popen(argv, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                stderr=subprocess.PIPE, bufsize=0,
                                start_new_session=os.name != "nt",
                                creationflags=subprocess.CREATE_NEW_PROCESS_GROUP
                                if os.name == "nt" else 0)
    except FileNotFoundError as error:
        raise Blocked("required executable unavailable") from error
    pending = queue.Queue(maxsize=8)
    cancelled = threading.Event()

    def read(stream, is_stdout):
        try:
            while not cancelled.is_set():
                chunk = stream.read(16384)
                while not cancelled.is_set():
                    try:
                        pending.put((is_stdout, chunk), timeout=0.05)
                        break
                    except queue.Full:
                        continue
                if not chunk:
                    return
        except OSError:
            return

    def feed():
        try:
            if data is not None:
                view = memoryview(data)
                while view and not cancelled.is_set():
                    written = proc.stdin.write(view[:16384])
                    view = view[written:]
        except (BrokenPipeError, OSError):
            pass
        finally:
            proc.stdin.close()

    workers = [threading.Thread(target=read, args=(stream, output), daemon=True)
               for stream, output in ((proc.stdout, True), (proc.stderr, False))]
    workers.append(threading.Thread(target=feed, daemon=True))
    for worker in workers:
        worker.start()
    output, size, closed = bytearray(), 0, 0
    deadline = time.monotonic() + timeout
    try:
        while closed < 2 or proc.poll() is None:
            require(time.monotonic() < deadline,
                    "command deadline exceeded; fixture state must be inspected")
            try:
                is_stdout, chunk = pending.get(timeout=min(0.05, max(0.001, deadline - time.monotonic())))
            except queue.Empty:
                continue
            if not chunk:
                closed += 1
                continue
            size += len(chunk)
            require(size <= OUTPUT_LIMIT, "command output exceeds bound")
            if is_stdout:
                output.extend(chunk)
        require(proc.returncode == expect, "command failed; inspect privately without retaining raw output")
        return output.decode("utf-8")
    finally:
        cancelled.set()
        if proc.poll() is None:
            if os.name == "nt":
                # Only the process tree started above, never name-wide cleanup.
                killer = Path(os.environ["SystemRoot"]) / "System32/taskkill.exe"
                subprocess.run([str(killer), "/PID", str(proc.pid), "/T", "/F"],
                               stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                               timeout=10, check=False)
            else:
                os.killpg(proc.pid, signal.SIGKILL)
            proc.wait(timeout=5)
        for worker in workers:
            worker.join(timeout=0.2)
        for stream in (proc.stdin, proc.stdout, proc.stderr):
            stream.close()


def command_checks():
    require(command([sys.executable, "-I", "-c", "print('ok')"]).strip() == "ok",
            "bounded capture failed")
    for script, timeout in (("import sys; sys.stderr.buffer.write(b'x' * 4194305)", 10),
                            ("import time; time.sleep(5)", 0.1)):
        try:
            command([sys.executable, "-I", "-c", script], timeout=timeout)
        except AssertionError:
            continue
        raise AssertionError("command resource bound was not enforced")


def poll(action, predicate, deadline=180):
    until = time.monotonic() + deadline
    while True:
        result = action()
        if predicate(result):
            return result
        if time.monotonic() >= until:
            raise AssertionError("observable postcondition deadline exceeded")
        time.sleep(2)


class Cluster:
    def __init__(self, args):
        self.args = args
        self.profile = load(args.profile)
        self.deployment = load(args.deployment)
        v = validator()
        require(v.is_valid(self.profile), "invalid runtime profile")
        semantic(self.profile)
        p = self.profile
        require(p.get("schemaVersion") == "spacesuit.runtime-profile/v1" and
                p.get("kind") == "kubernetes", "expected an owner-local runtime profile")
        require(p["runtimeId"] == args.allow_disposable_runtime, "disposable runtime not confirmed")
        require(v.is_valid(self.deployment) and
                self.deployment.get("schemaVersion") == "spacesuit.kubernetes-deployment/v3",
                "invalid deployment fixture")
        semantic(self.deployment)
        require(all(self.deployment[k] == p[k] for k in
                    ("runtimeId", "systemNamespace", "workloadNamespace")), "profile/deployment mismatch")
        require(all(p[k]["name"].startswith("spacesuit-qa-") for k in
                    ("systemNamespace", "workloadNamespace")), "only dedicated QA namespaces are allowed")
        require(v.evolve(schema={"$ref": "#/$defs/Session"}).is_valid(args.session), "invalid fixture session")
        require(v.evolve(schema={"$ref": "#/$defs/Id"}).is_valid(args.project_id), "invalid fixture project ID")
        self.kbase = [args.kubectl, "--kubeconfig", p["kubeconfigFile"], "--context", p["context"],
                      "--request-timeout=30s"]
        self.ns = p["workloadNamespace"]["name"]
        self.selector = ",".join(("spacesuit.runtime=" + label_value(p["runtimeId"]),
                                  "spacesuit.project=" + label_value(args.project_id),
                                  "spacesuit.session=" + label_value(args.session)))
        namespaces = [p["systemNamespace"], p["workloadNamespace"], self.deployment["networkEngine"]["namespace"]]
        require(all(n["name"].startswith("spacesuit-qa-") for n in namespaces), "outside QA namespaces")
        for expected in namespaces:
            current = json.loads(command(self.kbase + ["get", "namespace", expected["name"], "-o", "json"]))
            require(current["metadata"]["uid"] == expected["uid"], "namespace UID mismatch")
        help_text = command([args.spacesuit, "--help"])
        if "--runtime-profile" not in help_text:
            raise Blocked("WP-026 runtime-profile command is not implemented by this executable")

    def s(self, verb, *tail):
        selector = "--project" if verb in ("status", "stop", "remove") else "--registered-project"
        return command([self.args.spacesuit, "--runtime-profile", str(Path(self.args.profile).resolve()), verb,
                        selector, self.args.project_id, "--session", self.args.session,
                        *tail], timeout=300)

    def objects(self, resource):
        data = command(self.kbase + ["-n", self.ns, "get", resource, "-l", self.selector, "-o", "json"])
        return json.loads(data)["items"]

    def primary(self):
        pods = self.objects("pods")
        require(len(pods) == 1, "expected exactly one primary Pod")
        return pods[0]

    def claims(self):
        claims = self.objects("pvc")
        require(len(claims) == 2, "expected two independent environment claims")
        require(all(c["spec"]["accessModes"] == ["ReadWriteOncePod"] for c in claims), "wrong access mode")
        require(all(c["status"]["phase"] == "Bound" for c in claims), "claim not bound")
        return sorted(c["metadata"]["uid"] for c in claims)

    def ready(self):
        def is_ready(pods):
            return len(pods) == 1 and any(c.get("type") == "Ready" and c.get("status") == "True"
                                          for c in pods[0].get("status", {}).get("conditions", []))
        poll(lambda: self.objects("pods"), is_ready)
        return self.primary()["metadata"]["uid"]

    def marker(self, action, token):
        # These exact two synthetic files are the only data this checker writes.
        program = (
            "import os,sys,hashlib; from pathlib import Path;"
            "a,t=sys.argv[1:]; roots=[Path('/workspace'),Path(os.environ['CODEX_HOME'])];"
            "data=('wp026:'+t).encode(); name='.spacesuit-wp026-'+t;"
            "\nfor root in roots:\n"
            " p=root/name\n"
            " if a=='write':\n"
            "  fd=os.open(p,os.O_WRONLY|os.O_CREAT|os.O_EXCL|os.O_NOFOLLOW,0o600)\n"
            "  with os.fdopen(fd,'wb') as f: f.write(data); f.flush(); os.fsync(f.fileno())\n"
            "  d=os.open(root,os.O_RDONLY|os.O_DIRECTORY); os.fsync(d); os.close(d)\n"
            " else:\n"
            "  assert not p.is_symlink() and p.is_file() and p.read_bytes()==data\n"
            "  if a=='delete': p.unlink()\n"
            "print(hashlib.sha256(data).hexdigest())"
        )
        output = self.s("exec", "--", "python3", "-c", program, action, token).strip()
        require(output == hashlib.sha256(("wp026:" + token).encode()).hexdigest(), "durable marker mismatch")


def live(args):
    c = Cluster(args)
    require(not any(c.objects(r) for r in ("pods", "statefulsets", "pvc")),
            "fixture selection is not empty; do not adopt or discard existing work")
    token = uuid.uuid4().hex
    started = time.monotonic()

    def result(case):
        print(json.dumps({"case": case + "/command-subchecks", "verdict": "PASS",
                          "elapsed_seconds": round(time.monotonic() - started, 3),
                          "full_scenario_verdict": "UNVERIFIED"}), flush=True)

    command([args.spacesuit, "--runtime-profile", str(Path(args.profile).resolve()), "project", "register",
             "--project", str(Path(args.fixture_project).resolve()), "--format", "json"], timeout=300)
    require(not any(c.objects(r) for r in ("pods", "statefulsets", "pvc")), "registration created compute")
    result("K04")
    c.s("launch", "--format", "json")
    first = c.ready()
    claims = c.claims()
    c.marker("write", token)
    c.s("launch", "--format", "json")
    require(c.ready() == first and c.claims() == claims, "healthy launch replaced compute or storage")
    c.marker("read", token)
    result("K05")
    c.s("stop")
    poll(lambda: c.objects("pods"), lambda items: not items)
    states = c.objects("statefulsets")
    require(len(states) == 1 and states[0]["spec"]["replicas"] == 0, "stop did not retain stopped intent")
    require(c.claims() == claims, "stop changed retained claims")
    c.s("launch", "--format", "json")
    require(c.ready() != first and c.claims() == claims, "retained start identity incorrect")
    c.marker("read", token)
    result("K07")
    pod = c.primary()
    deletion = {"apiVersion": "v1", "kind": "DeleteOptions", "gracePeriodSeconds": 60,
                "preconditions": {"uid": pod["metadata"]["uid"]}}
    uri = "/api/v1/namespaces/" + c.ns + "/pods/" + pod["metadata"]["name"]
    command(c.kbase + ["delete", "--raw", uri, "-f", "-"], stdin=json.dumps(deletion))
    poll(lambda: c.objects("pods"),
         lambda items: len(items) == 1 and items[0]["metadata"]["uid"] != pod["metadata"]["uid"])
    c.ready()
    require(c.claims() == claims, "replacement changed retained claims")
    c.marker("read", token)
    result("K11")
    c.marker("delete", token)
    if args.cleanup:
        c.s("remove", "--yes", "--format", "json")
        for resource in ("pods", "statefulsets", "pvc", "services", "networkpolicies"):
            poll(lambda r=resource: c.objects(r), lambda items: not items)
        result("K30")
    print(json.dumps({"scope": "portable-command-subchecks", "g12": "UNVERIFIED",
                      "real_clients_security_operator_cases": "NOT_RUN",
                      "fixture_environment": "removed" if args.cleanup else "retained",
                      "project_registration": "retained"}))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="mode", required=True)
    sub.add_parser("check", help="validate specification examples/catalog without a cluster")
    sub.add_parser("list", help="list all required cases")
    run = sub.add_parser("run", help="mutate only an explicitly confirmed disposable QA runtime")
    run.add_argument("--profile", required=True)
    run.add_argument("--deployment", required=True, help="matching private deployment fixture for engine identity")
    run.add_argument("--fixture-project", required=True)
    run.add_argument("--project-id", required=True)
    run.add_argument("--session", default="qa-wp026")
    run.add_argument("--allow-disposable-runtime", required=True)
    run.add_argument("--spacesuit", default="spacesuit")
    run.add_argument("--kubectl", default="kubectl")
    run.add_argument("--cleanup", action="store_true", help="remove only this selected test environment after success")
    args = parser.parse_args()
    try:
        if args.mode == "check":
            check()
        elif args.mode == "list":
            for item in load(HERE / "scenarios.json")["scenarios"]:
                print(item["id"], item["title"])
        else:
            live(args)
        return 0
    except Blocked as error:
        print(json.dumps({"verdict": "BLOCKED", "reason": str(error), "g12": "UNVERIFIED"}))
        return 2
    except (AssertionError, ValueError, KeyError, OSError) as error:
        # Do not print command output, input documents or file paths.
        print(json.dumps({"verdict": "FAIL", "reason": type(error).__name__,
                          "fixture_cleanup": "inspect exact task-owned resources; not automatic",
                          "g12": "UNVERIFIED"}))
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
