# Use the SDK integration skill

Copy [the local-intelligence folder](../skills/local-intelligence) into the skill directory supported by your coding agent. For Codex, run this from a checkout. Choose a different destination if you already have a customised copy.

```sh
mkdir -p ~/.codex/skills
cp -Ri skills/local-intelligence ~/.codex/skills/
```

Start a new session in your application and try this request.

> Use $local-intelligence to add offline search to my notes app. Show the source page, handle missing evidence and test without network access.

The skill explains the request shapes, model setup, review steps and offline checks. It does not install dependencies or weights by itself. [Read the instructions](../skills/local-intelligence/SKILL.md) before using it.
