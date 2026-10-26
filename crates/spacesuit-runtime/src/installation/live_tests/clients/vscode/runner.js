const vscode = require("vscode");
const fs = require("node:fs/promises");
const path = require("node:path");

exports.activate = () => {};
exports.deactivate = () => {};

function check(condition) {
  if (!condition) throw new Error("check failed");
}

async function runTask(task) {
  let execution;
  let complete;
  const early = new Map();
  const ended = new Promise(resolve => { complete = resolve; });

  // Observe completion even if the process exits before executeTask resolves.
  const listener = vscode.tasks.onDidEndTaskProcess(event => {
    if (!execution) {
      early.set(event.execution, event.exitCode);
    } else if (event.execution === execution) {
      complete(event.exitCode);
    }
  });

  try {
    execution = await vscode.tasks.executeTask(task);
    if (early.has(execution)) complete(early.get(execution));
    // The owning launcher bounds the complete client lifetime.
    const exitCode = await ended;
    check(exitCode === 0);
    return exitCode;
  } finally {
    listener.dispose();
  }
}

exports.run = async function () {
  let stage = "input";
  let uri;
  const resultPath = process.env.SPACESUIT_K8S_VSCODE_RESULT;
  try {
    const alias = process.env.SPACESUIT_K8S_VSCODE_ALIAS;
    const phase = process.env.SPACESUIT_K8S_VSCODE_PHASE;
    check(alias && (phase === "first" || phase === "second"));
    check(resultPath && path.isAbsolute(resultPath));

    stage = "host";
    const extension = vscode.extensions.getExtension("spacesuit.wp026-k10-probe");
    check(process.platform === "win32" || process.platform === "darwin");
    check(extension?.extensionKind === vscode.ExtensionKind.UI);
    check(vscode.env.remoteName === "ssh-remote");
    check(vscode.workspace.isTrusted);

    stage = "workspace";
    const folders = vscode.workspace.workspaceFolders || [];
    check(folders.length === 1);
    const folder = folders[0];
    check(folder.uri.scheme === "vscode-remote");
    check(folder.uri.authority === "ssh-remote+" + alias);
    check(folder.uri.path === "/workspace");

    stage = "open";
    uri = vscode.Uri.joinPath(folder.uri, ".k10", "calculator.sh");
    const document = await vscode.workspace.openTextDocument(uri);
    stage = "show";
    const editor = await vscode.window.showTextDocument(document);
    const before = document.getText();
    const first = phase === "first";
    const functionName = first ? "subtract" : "multiply";
    const operator = first ? "-" : "*";
    const testPhase = first ? "editor1" : "editor2";

    stage = "edit";
    const existing = new RegExp("\\b" + functionName + "\\s*\\(\\s*\\)");
    check(!existing.test(before));
    const addition = "\n" + functionName + "() {\n"
      + "    printf '%s\\n' \"$(($1 " + operator + " $2))\"\n"
      + "}\n";
    check(await editor.edit(edit => {
      edit.insert(document.positionAt(before.length), addition);
    }));
    check(document.getText() === before + addition);

    stage = "save";
    check(await document.save());
    check(!document.isDirty && document.getText() === before + addition);

    stage = "task";
    const taskExitCode = await runTask(new vscode.Task(
      { type: "shell" },
      folder,
      "Spacesuit K10 " + testPhase,
      "spacesuit",
      new vscode.ShellExecution(
        "sh",
        ["/workspace/.k10/test.sh", testPhase],
        { cwd: "${workspaceFolder}" }
      ),
      []
    ));

    stage = "result";
    await fs.writeFile(resultPath, JSON.stringify({
      phase,
      remoteName: vscode.env.remoteName,
      authority: folder.uri.authority,
      documentSaved: true,
      taskExitCode
    }) + "\n", { flag: "wx" });
  } catch {
    let fileStat = "unobserved";
    if (uri && (stage === "open" || stage === "show")) {
      try {
        await vscode.workspace.fs.stat(uri);
        fileStat = "present";
      } catch (error) {
        fileStat = error instanceof vscode.FileSystemError && [
          "FileNotFound", "FileExists", "FileNotADirectory", "FileIsADirectory",
          "NoPermissions", "Unavailable", "Unknown"
        ].includes(error.code) ? error.code : "other";
      }
    }
    try {
      if (resultPath && path.isAbsolute(resultPath)) {
        await fs.writeFile(resultPath, JSON.stringify({ failureStage: stage, fileStat }) + "\n", { flag: "wx" });
      }
    } catch {}
    // Keep failure diagnostics bounded and free of original errors or paths.
    throw new Error("K10 " + stage + " failed");
  }
};
