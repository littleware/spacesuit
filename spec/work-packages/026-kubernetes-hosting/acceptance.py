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
        a, b = document["systemNamespace"], document["workloadNamespace"]
        require(a["name"] != b["name"] and a["uid"] != b["uid"], "namespaces overlap")
        if "strongNetwork" in document:
            guard = document["strongNetwork"]["guardNamespace"]
            require(all(guard["name"] != n["name"] and guard["uid"] != n["uid"]
                        for n in (a, b)), "guard namespace overlaps")
            nodes = document["strongNetwork"]["nodes"]
            require(len({n["name"] for n in nodes}) == len(nodes) ==
                    len({n["uid"] for n in nodes}), "duplicate strong node identity")
    if "quotas" in document:
        q = document["quotas"]
        require(q["maxRunningEnvironments"] <= q["maxEnvironments"], "invalid quotas")
        resources = list(document["resources"].values())
        if "strongNetwork" in document:
            resources += [document["strongNetwork"][key]
                          for key in ("nodeGuardResources", "policyResources")]
        for item in resources:
            require(item["cpuRequestMilli"] <= item["cpuLimitMilli"], "CPU request exceeds limit")
            require(item["memoryRequestMiB"] <= item["memoryLimitMiB"], "memory request exceeds limit")
        for value in document["network"]["clusterCidrs"]:
            require(ipaddress.ip_network(value).version == 4, "unsupported IP family")
        for key in ("dnsServiceIps", "apiEndpointIps", "metadataIps"):
            for value in document["network"][key]:
                require(ipaddress.ip_address(value).version == 4, "unsupported IP family")


def validator(contract="backend-kubernetes"):
    try:
        from jsonschema import Draft202012Validator, FormatChecker
        from referencing import Registry, Resource
    except ImportError as error:
        raise Blocked("Use the repository specification tooling Python environment with jsonschema") from error
    schema = load(CONTRACT / "schema.json")
    network = load(CONTRACT.parent / "network-control/schema.json")
    Draft202012Validator.check_schema(schema)
    Draft202012Validator.check_schema(network)
    registry = Registry().with_resources((s["$id"], Resource.from_contents(s))
                                         for s in (schema, network))
    selected = schema if contract == "backend-kubernetes" else network
    return Draft202012Validator(selected, registry=registry, format_checker=FormatChecker())


def strong_checks(v):
    bundle = load(CONTRACT / "strong-example.json")
    nv = validator("network-control")
    for name, document in bundle.items():
        if name == "description":
            continue
        selected = v if name.startswith(("NodeGuard", "PolicyService", "PrimaryProcess")) else nv
        require(selected.evolve(schema={"$ref": selected.schema["$id"] +
                                       "#/$defs/" + name}).is_valid(document),
                "strong contract example rejected: " + name)
    require(nv.schema["$defs"]["KubernetesGuardTarget"]["properties"]["runtimeId"] ==
            v.schema["$defs"]["Id"], "guard runtime identity contract drift")
    # These mutations exercise accepted authority/containment boundaries.
    negatives = [
        ("NetworkPolicyPlan", ("input", "defaultEgress"), "allow"),
        ("NetworkPolicyPlan", ("admissionGate", "initialState"), "open"),
        ("NetworkPolicyPlan", ("topology", "persistentControlPlaneSidecarCount"), 1),
        ("NetworkPolicyPlan", ("topology", "nodeGuardControl"), "public-http"),
        ("GatewayPlan", ("genericForwardProxy",), True),
        ("GatewayPlan", ("injectsTrustAnchor",), True),
        ("GatewayPlan", ("listenerBinding", "resolverTargetPort"), 53),
        ("NetworkReceipt", ("kubernetesStrong", "nodeState"), "unverifiable"),
        ("NetworkReceipt", ("kubernetesStrong", "podState"), "mismatched"),
        ("NetworkReceipt", ("kubernetesStrong", "nodeFloorActive"), False),
        ("NetworkReceipt", ("kubernetesStrong", "podGuardInitTerminated"), False),
        ("NetworkReceipt", ("kubernetesStrong", "policyServiceHealthy"), False),
        ("NetworkReceipt", ("kubernetesStrong", "freshForMilliseconds"), 1001),
        ("NetworkReceipt", ("kubernetesStrong", "nodeProgramDigest"), None),
        ("NetworkReceipt", ("kubernetesStrong", "listenerBindingDigest"), None),
        ("BaselineIsolationPlan", ("containmentClaim",), "verified"),
        ("NodeGuardRequest", ("operation",), "shell"),
        ("NodeGuardRequest", ("command",), ["arbitrary"]),
        ("NodeGuardResponse", ("target", "hostInterfaceIndex"), 0),
        ("NodeGuardResponse", ("nodeProgramDigest",), None),
        ("NodeGuardResponse", ("podProgramDigest",), None),
        ("PrimaryProcessObservation", ("appServerProcesses", 0, "pid"), 0),
    ]
    for name, path, value in negatives:
        doc = copy.deepcopy(bundle[name])
        leaf = doc
        for key in path[:-1]:
            leaf = leaf[key]
        leaf[path[-1]] = value
        selected = v if name.startswith(("NodeGuard", "PolicyService", "PrimaryProcess")) else nv
        require(not selected.evolve(schema={"$ref": selected.schema["$id"] +
                                           "#/$defs/" + name}).is_valid(doc),
                "strong boundary mutation accepted")
    for name, field in (("NetworkReceipt", "kubernetesStrong"),
                        ("GatewayPlan", "listenerBinding")):
        doc = copy.deepcopy(bundle[name])
        del doc[field]
        require(not nv.is_valid(doc), "required strong evidence missing")
    request = copy.deepcopy(bundle["NodeGuardRequest"])
    request["operation"] = "prepare"
    require(not v.is_valid(request), "prepare accepted without policy")
    request.update(policy=bundle["NetworkPolicyPlan"],
                   listeners=bundle["GatewayPlan"]["listenerBinding"])
    require(v.is_valid(request), "typed prepare rejected")
    request["operation"] = "inspect"
    require(not v.is_valid(request), "inspect accepted mutation authority")
    unavailable = copy.deepcopy(bundle["NodeGuardResponse"])
    unavailable.update(state="unverifiable", nodeProgramDigest=None,
                       podProgramDigest=None, nodeFloorDigest=None, nodeFloorActive=False)
    require(v.is_valid(unavailable), "unknown observations require invented evidence")
    removed = copy.deepcopy(bundle["NodeGuardResponse"])
    removed.update(state="removed", nodeProgramDigest=None, podProgramDigest=None)
    require(v.is_valid(removed), "confirmed removal cannot represent absent target programs")
    strong_semantic(bundle)
    for name, path, value in (
        ("GatewayPlan", ("listenerBinding", "policyPodUid"),
         "00000099-0099-4099-8099-000000000099"),
        ("GatewayPlan", ("listenerBinding", "routes", 0, "routePort"), 8443),
        ("GatewayPlan", ("listenerBinding", "routes", 0, "routeId"), "undeclared"),
        ("PolicyServiceConfiguration", ("input", "routes"), []),
    ):
        candidate = copy.deepcopy(bundle)
        leaf = candidate[name]
        for key in path[:-1]:
            leaf = leaf[key]
        leaf[path[-1]] = value
        try:
            strong_semantic(candidate)
        except AssertionError:
            continue
        raise AssertionError("cross-binding authority mismatch accepted")
    deployment = next(x for x in load(CONTRACT / "examples.json")["valid"]
                      if "strongNetwork" in x)
    deployment["strongNetwork"]["guardNamespace"] = deployment["workloadNamespace"]
    try:
        semantic(deployment)
    except AssertionError:
        pass
    else:
        raise AssertionError("overlapping guard authority accepted")
    return len(negatives) + 9


def strong_semantic(bundle):
    plan = bundle["NetworkPolicyPlan"]
    listeners = bundle["GatewayPlan"]["listenerBinding"]
    service = bundle["PolicyServiceConfiguration"]
    binding = bundle["NetworkReceipt"]["kubernetesStrong"]["binding"]
    response = bundle["NodeGuardResponse"]
    programs = [response[key] for key in
                ("nodeProgramDigest", "podProgramDigest", "nodeFloorDigest")]
    program_digest = "sha256:" + hashlib.sha256(
        json.dumps(programs, separators=(",", ":")).encode("utf-8")).hexdigest()
    require(bundle["NodeGuardRequest"]["expectedProgramDigest"] ==
            bundle["NetworkReceipt"]["observedRuleDigest"] == program_digest,
            "compiled program pair differs")
    require(plan["policyId"] == listeners["policyId"] == service["policyId"],
            "policy identities differ")
    require(plan["input"] == service["input"], "policy service changed route intent")
    require(listeners["routes"] == service["routes"], "policy listener maps differ")
    for listener_key, receipt_key in (
        ("policyPodUid", "policyPodUid"), ("policyContainerId", "policyContainerId"),
        ("policyBootNonceDigest", "policyBootNonceDigest"),
        ("serviceUid", "policyServiceUid"), ("endpointSliceUid", "policyEndpointSliceUid"),
        ("endpointInventoryDigest", "policyEndpointInventoryDigest"),
    ):
        require(listeners[listener_key] == binding[receipt_key], "listener identity differs")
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
    strong_rejections = strong_checks(v)
    catalog = load(HERE / "scenarios.json")
    require(catalog["execution"] == "automated" and catalog["cluster"] == "local-k3d"
            and catalog["manualAcceptance"] is False, "wrong acceptance execution policy")
    scenarios = catalog["scenarios"]
    require([s["id"] for s in scenarios] == [f"K{i:02d}" for i in range(1, 39)], "catalog incomplete")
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
                      "strong_boundary_rejections": strong_rejections,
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
        v = validator()
        require(v.is_valid(self.profile), "invalid runtime profile")
        semantic(self.profile)
        p = self.profile
        require(p.get("schemaVersion") == "spacesuit.runtime-profile/v1" and
                p.get("kind") == "kubernetes", "expected an owner-local runtime profile")
        require(p["runtimeId"] == args.allow_disposable_runtime, "disposable runtime not confirmed")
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
        for key in ("systemNamespace", "workloadNamespace"):
            expected = p[key]
            current = json.loads(command(self.kbase + ["get", "namespace", expected["name"], "-o", "json"]))
            require(current["metadata"]["uid"] == expected["uid"], "namespace UID mismatch")
        help_text = command([args.spacesuit, "--help"])
        if "--runtime" not in help_text:
            raise Blocked("WP-026 runtime-profile command is not implemented by this executable")

    def s(self, verb, *tail):
        selector = "--project" if verb in ("status", "stop", "remove") else "--registered-project"
        return command([self.args.spacesuit, "--runtime", str(Path(self.args.profile).resolve()), verb,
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

    command([args.spacesuit, "--runtime", str(Path(args.profile).resolve()), "project", "register",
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
