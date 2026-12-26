---
title: Introducing Spacesuit
description: Why I built Spacesuit, what it does today and what comes next. Equip your agents. Set the rules. Pick up anywhere.
sidebar: false
aside: false
prev: false
next: false
pageClass: ss-page
---

# Introducing Spacesuit

<p class="ss-lede">Equip your agents. Set the rules. Pick up anywhere.</p>

<p class="ss-byline">Einar Myhrer, creator of Spacesuit</p>

<figure class="ss-figure">
  <video controls preload="metadata" playsinline poster="/media/posters/01-close-the-laptop.jpg" src="/media/01-close-the-laptop.mp4">
    <track kind="captions" srclang="en" label="English" src="/media/01-close-the-laptop.vtt" />
  </video>
  <figcaption>Close the laptop. Keep working. 1:15</figcaption>
</figure>

Spacesuit is open source today. It gives your coding agents a complete workstation for a real project, with exactly the access you allow, and it lets you pick up their work from anywhere: Codex Desktop, the Codex CLI, Codex Remote on your phone, VS Code or Slack.

It started as a workaround for one annoyance and grew one problem at a time. Here is how it got here, what it does today and where it is going.

## How it started

**Let the agent work.** Running Codex CLI and Claude Code meant approving one action after another, and an agent cannot work on its own when it stops every few minutes. Yolo mode ends the interruptions, but it only makes sense when the agent is contained. So I put Codex CLI in a container and let it run in yolo mode there. That worked fairly well, apart from a fiddly terminal connection between the host and the container.

**One workstation per project.** Every project needed its own tools, binaries and skills, and some of them clashed when they were all installed on my computer at once. Since Codex already ran in a container, I made each container easy to tailor to its project: a pre-built development environment in a box. It lives in the project's repository, so the whole team shares it, and a new developer has a complete setup on day one.

**The official apps instead of a terminal pipe.** Talking to Codex in the container over that terminal connection was becoming a chore. It was better to use the official clients, Codex Desktop, the Codex CLI and Codex Remote on the phone: less for me to maintain, and interfaces everyone already knows. Spacesuit registers each environment, so you can pair a client without running Codex Desktop on your own computer.

**Slack for what the apps can't do.** The official apps need an environment that is already running. You cannot start one from your phone, or add another. I also wanted room for other harnesses, such as Claude and Pi. So I added Slack. From Slack you start environments and tasks, and the agent tells you when it needs an answer or has finished, so you are not glued to the screen. Radio connects your project's Slack channel to the agent. Codex still uses OpenAI's services.

<figure class="ss-figure">
  <img src="/media/screenshots/02-slack-question.png" alt="The Answer questions form in Slack: the test database is empty, seed it with the fixture orders? Two choices, the first one recommended, and a box for your own answer." />
  <figcaption>The agent asks. You answer from Slack, on any device.</figcaption>
</figure>

**Close the laptop.** On a laptop, environments stop when the laptop does. You can start them again, but the agents lose time they could have spent working. So Spacesuit also runs environments on Kubernetes. With [an existing cluster](/docs/concepts/kubernetes.md) running on Linux ARM64 or AMD64, work can continue while your laptop is off. You still use the same clients: Codex Desktop, the Codex CLI and Codex Remote on iPhone or Android.

**Agents that talk.** With Slack in place, agents can also talk to each other. It is early, but promising, and I expect agent-to-agent work to keep getting better.

## What it does today

- **Native on macOS and Windows.** Install it with Homebrew on a Mac, or from the release download on Windows.
- **Built for each project.** Run `spacesuit init` to create the [starter files](/docs/getting-started/first-project.md). Add your tools to the Dockerfile and set access rules in `spacesuit.yaml`.
- **Your rules.** Files, credentials and network access are only what you allow, and `spacesuit policy` shows exactly what that is.
- **Any interface.** Codex Desktop, the Codex CLI, Codex Remote, VS Code and Slack all open the same environment, and the Codex apps and Slack resume the same Codex thread.
- **Slack.** Notifications, answers, new environments and tasks, and discussions between agents.
- **Your own cluster.** Prepare your existing Kubernetes cluster, name the runtime in your project settings and register the project.
- **Clean removal.** Preview what will go and what will stay with `spacesuit remove --dry-run`. Run `spacesuit remove` when you're ready.

The [home page](/) shows each of these in more detail.

## What it is not, yet

- The computer or cluster that runs an environment has to stay on and online.
- Codex is the only agent so far. Claude and Pi come next.
- Slack is the only chat app so far.

## How it works

Each project gets its own Linux container, built from the project's Dockerfile on top of the Spacesuit base image. Codex runs inside it, so the agent can work without approval prompts while the container keeps it in. Spacesuit enforces your access rules from outside the container, so the agent cannot change them. The official Codex clients connect to the environment, and a Slack app carries notifications, answers and new tasks between you and your agents. On Kubernetes, a Runtime Controller starts, stops and recovers environments, each with its own disk.

<FigureCarousel class="ss-figure" :labels="['Docker', 'Kubernetes']">
  <figure>
    <NarrowDiagram />
    <img class="ss-light-only" src="/media/diagrams/spacesuit-on-your-computer-light.svg" width="1280" height="800" alt="On your computer: Codex Desktop, the Codex CLI and VS Code reach Docker on the same computer through the engine socket and SSH on loopback. A Runtime Controller registers and launches environments and an optional Radio Hub connects to Slack. Each environment is one container in a contained area whose access is set from outside; in strong mode a setup instance installs its rules and the native host controller passes only allowed servers, ports and protocols." />
    <img class="ss-dark-only" src="/media/diagrams/spacesuit-on-your-computer-dark.svg" width="1280" height="800" alt="On your computer: Codex Desktop, the Codex CLI and VS Code reach Docker on the same computer through the engine socket and SSH on loopback. A Runtime Controller registers and launches environments and an optional Radio Hub connects to Slack. Each environment is one container in a contained area whose access is set from outside; in strong mode a setup instance installs its rules and the native host controller passes only allowed servers, ports and protocols." />
    <figcaption>Spacesuit on your computer.</figcaption>
  </figure>
  <figure>
    <NarrowDiagram cluster />
    <img class="ss-light-only" src="/media/diagrams/spacesuit-private-cloud-light.svg" width="1280" height="800" alt="Your private cloud: one setup command prepares your Kubernetes cluster, and your computer can then be off. A Runtime Controller registers and launches environments and an optional Radio Hub connects to Slack. Each environment is one Pod with its own disk in a contained area whose access is set from outside; a network engine on every node installs its rules, and in strong mode a policy Pod passes only allowed servers, ports and protocols." />
    <img class="ss-dark-only" src="/media/diagrams/spacesuit-private-cloud-dark.svg" width="1280" height="800" alt="Your private cloud: one setup command prepares your Kubernetes cluster, and your computer can then be off. A Runtime Controller registers and launches environments and an optional Radio Hub connects to Slack. Each environment is one Pod with its own disk in a contained area whose access is set from outside; a network engine on every node installs its rules, and in strong mode a policy Pod passes only allowed servers, ports and protocols." />
    <figcaption>Spacesuit on your own cluster.</figcaption>
  </figure>
</FigureCarousel>

## Get started

Once the [Homebrew formula](https://github.com/spacesuitdev/homebrew-spacesuit) is available, run these commands on your Mac from a Git project.

```console
brew install spacesuitdev/spacesuit/spacesuit
spacesuit init
spacesuit policy
spacesuit launch --connect
```

On Windows, download Spacesuit from the [latest stable release](https://github.com/spacesuitdev/spacesuit/releases/latest). The [install guide](../install.md) covers both.

## What comes next

Claude and Pi harnesses, so each environment can run the agent you choose. Discord, Matrix, Telegram and Teams alongside Slack. And more for agents that work together.

Spacesuit is open source under the Apache License 2.0. Try it, and tell me what works and what breaks. Issues and ideas are welcome on [GitHub](https://github.com/spacesuitdev/spacesuit).

<div class="ss-cta">
  <a class="primary" href="/install">Install Spacesuit</a>
  <a href="/docs/">Read the docs</a>
</div>
