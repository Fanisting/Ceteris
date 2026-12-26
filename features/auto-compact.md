# Automatic compact

Set a context size, and Ceteris sends `/compact` for you when a Claude Code or Codex tab grows past it.

## Turning it on

Settings, Ceteris, **Compact at a context size**. It is off by default. Press + for 100k tokens, then 50k more with each press, up to 950k. Press − below 100k to turn it off.

The size is in tokens because Claude Code does not record how large its window is. Pick a number below your model's window: for example, 150k for a 200k window. One setting covers all tabs.

## When it sends

Ceteris sends `/compact` after a turn ends, never in the middle of one. The tab must be quiet for 3 seconds, with no typing in it for 10 seconds.

- **A draft in the input box stays.** Ceteris takes its own text back, sends nothing, and tries again after the next turn.
- **A tab waiting on a question is left alone.**
- **Tabs reopened at launch wait for their first new turn.**
- **A failed or cancelled compact is not repeated** until the context has dropped below your size once.

It works for local tabs whose conversation id Ceteris knows from the agent's hooks. SSH tabs are not covered.

Related: [Name commands](name-commands.md), [Model and effort](agent-model-effort.md).
