#!/usr/bin/env python3
"""WP-026 executable specification checks and bounded live command subchecks.

This is test tooling, not a product runtime. Live checks require the future
WP-026 implementation and explicit disposable-fixture selection. Real-client,
security, fault and operator procedures in acceptance.md remain mandatory.
"""
from __future__ import annotations

import argparse
import ast
import hashlib
import ipaddress
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import time
import uuid

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[2]
CONTRACT = REPO / "spec/system/interfaces/backend-kubernetes"
PORTABLE = ("K04", "K05", "K07", "K11", "K30")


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
    if "quotas" in document:
        q = document["quotas"]
        require(q["maxRunningEnvironments"] <= q["maxEnvironments"], "invalid quotas")
        for item in document["resources"].values():
            require(item["cpuRequestMilli"] <= item["cpuLimitMilli"], "CPU request exceeds limit")
            require(item["memoryRequestMiB"] <= item["memoryLimitMiB"], "memory request exceeds limit")
        for value in document["network"]["clusterCidrs"]:
            require(ipaddress.ip_network(value).version == 4, "unsupported IP family")
        for key in ("dnsServiceIps", "apiEndpointIps", "metadataIps"):
            for value in document["network"][key]:
                require(ipaddress.ip_address(value).version == 4, "unsupported IP family")


def validator():
    try:
        from jsonschema import Draft202012Validator
    except ImportError as error:
        raise Blocked("Use the repository specification tooling Python environment with jsonschema") from error
    schema = load(CONTRACT / "schema.json")
    Draft202012Validator.check_schema(schema)
    return Draft202012Validator(schema)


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
    scenarios = load(HERE / "scenarios.json")["scenarios"]
    require([s["id"] for s in scenarios] == [f"K{i:02d}" for i in range(1, 33)], "catalog incomplete")
    runbook = (HERE / "acceptance.md").read_text(encoding="utf-8")
    for item in scenarios:
        require(item["required"] is True, "required scenario was weakened")
        require(f'id="{item["id"].lower()}"' in runbook, "missing executable procedure")
        matches = list((REPO / "spec/modules/backend-kubernetes/testcases").rglob(item["testcase"] + ".md"))
        require(len(matches) == 1, "testcase trace missing or duplicated")
    ast.parse(Path(__file__).read_text(encoding="utf-8"))
    print(json.dumps({"scope": "specification-only", "verdict": "PASS",
                      "valid_examples": len(examples["valid"]),
                      "rejected_examples": len(examples["invalid"]) + len(examples.get("invalidSemantic", [])),
                      "identity_cases": len(examples["identityCases"]),
                      "required_scenarios": len(scenarios), "live_cases_run": 0}))


def command(argv, *, stdin=None, timeout=120, expect=0):
    try:
        proc = subprocess.run(argv, input=stdin, capture_output=True, text=True,
                              encoding="utf-8", timeout=timeout, check=False)
    except FileNotFoundError as error:
        raise Blocked("required executable unavailable") from error
    except subprocess.TimeoutExpired as error:
        raise AssertionError("command deadline exceeded; fixture state must be inspected") from error
    require(len(proc.stdout) + len(proc.stderr) <= 4 * 1024 * 1024, "command output exceeds bound")
    require(proc.returncode == expect, "command failed; inspect privately without retaining raw output")
    return proc.stdout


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
