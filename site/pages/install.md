---
title: Install
description: Install Spacesuit with Homebrew on macOS or from the release download on Windows, open your first project, and set up your own Kubernetes cluster.
sidebar: false
aside: false
prev: false
next: false
pageClass: ss-page
---

# Install

<p class="ss-lede">Spacesuit runs natively on macOS and Windows. Your project can run locally or on your own Kubernetes cluster. Check the <a href="https://github.com/spacesuitdev/spacesuit/releases">release page</a> for a stable version before installing.</p>

## What you need

- **macOS** on Apple silicon or Intel with OrbStack or Docker Desktop, or **Windows 10 x64** with Docker Desktop in Linux-container mode.
- The official **Codex** client, available on your `PATH`.
- Optional: **VS Code** with the Dev Containers extension, and **Slack** on any device for Radio.

The [platform matrix](/docs/reference/platform-matrix.md) lists the host and runtime combinations.

## macOS

Once the formula is available, install it from the [Spacesuit tap](https://github.com/spacesuitdev/homebrew-spacesuit) with [Homebrew](https://brew.sh):

```console
brew install spacesuitdev/spacesuit/spacesuit
spacesuit --version
```

Homebrew picks the build for your Mac, Apple silicon or Intel, and installs the shell completions with it. It does not install a container runtime, so install and start OrbStack or Docker Desktop yourself.

- **Update:** `brew upgrade spacesuitdev/spacesuit/spacesuit`
- **Uninstall:** `brew uninstall spacesuitdev/spacesuit/spacesuit` removes the command and its completions. Your environments stay; run `spacesuit remove all` first to remove them too.

Each [stable release](https://github.com/spacesuitdev/spacesuit/releases/latest) also has a signed DMG for Apple silicon and one for Intel, if you would rather install without Homebrew. The [macOS guide](/docs/getting-started/macos.md) explains installing from one.

## Windows

1. Download `spacesuit-<version>-windows-x86_64.zip` and its `.sha256` file from the [latest stable release](https://github.com/spacesuitdev/spacesuit/releases/latest).
2. Check the download against its `.sha256` file and the release signature. For example, run the following in PowerShell from the download folder. A matching checksum prints `True`.

   ```powershell
   $sum = (Get-Content .\spacesuit-*-windows-x86_64.zip.sha256).Split(' ')[0]
   (Get-FileHash .\spacesuit-*-windows-x86_64.zip).Hash -eq $sum
   ```

3. Extract the ZIP. Open a terminal in the extracted folder and run the installer. It adds Spacesuit to your user `PATH` without administrator rights.

   ```text
   .\spacesuit-setup.exe install
   ```

4. Open a new terminal and check the installation:

   ```text
   spacesuit --version
   ```

- **Update:** run `spacesuit-setup.exe install` from a newer release.
- **Uninstall:** `spacesuit-setup.exe uninstall` removes Spacesuit and its `PATH` entry. Your environments stay; run `spacesuit remove all` first to remove them too.

Full guide: [Windows](/docs/getting-started/windows.md).

## Your first project

In your project folder:

```console
spacesuit init
spacesuit policy
spacesuit launch --connect
```

`spacesuit init` writes the project settings under `.devcontainer/` and starts nothing. `spacesuit policy` shows exactly what the environment can reach. `spacesuit launch --connect` creates the environment and opens Codex in it.

Continue with [your first project](/docs/getting-started/first-project.md).

## Your own Kubernetes cluster

Your environments keep running while your computer is off as long as the cluster stays online.

1. Run `spacesuit runtime add home-lab`. It prepares an existing cluster for you: namespaces, certificates, storage and the network engine, including nodes added later.
2. Add `runtime: home-lab` to the project's `.devcontainer/spacesuit.yaml` and run `spacesuit project register`.
3. Launch the project as usual. Its environment now runs on the cluster.

Use an existing cluster with Linux ARM64 or AMD64 nodes. Kubernetes 1.36 on k3d is the reference setup. Read [Kubernetes hosting](/docs/concepts/kubernetes.md) for storage, network policy and the differences from Docker.
