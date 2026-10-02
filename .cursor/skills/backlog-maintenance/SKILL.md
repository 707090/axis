---
name: backlog-maintenance
description: >-
  Maintain the Axis Trello backlog: create/update cards, prompt when plans
  defer work, apply full/short card formats, and attach Cloud/Local launch
  links. Use when filing backlog items, moving work to future work, creating
  or updating Trello cards, generating launch links, or closing delivered
  backlog work.
---

# Backlog maintenance (Trello)

Source of truth is the **Axis** Trello board — not markdown under `docs/` (that tree is retired; do not create or update backlog files there).

- Board: https://trello.com/b/sUbHXXbv/axis
- Use the Trello MCP (`trelloRead*` / `trelloWrite*`) for all backlog reads and writes.

## Lists (scope)

| List | Scope |
| --- | --- |
| **Backend** | Rules engine (`engine/`) and HTTP server (`server/`). Not client/full-stack unless a Frontend card says so. |
| **Frontend** | Game client UI (`client/`) only. |
| **Lobby** | Lobby SPA (`lobby/`), lobby OpenAPI (`openapi/lobby.yaml`), and lobby HTTP that is not game-rules work. |
| **Testing** | Scenario authoring / playtest tooling (`axis-scenario`, store hydrate for Scott, agent wrappers, ScenarioCtx APIs). Not product play-UI unless a Frontend card says so. |
| **RL** | Agent / self-play training path: legal-action generators, gym-like `Session` env, baselines, eval harnesses, and related curriculum rulesets. Not play-UI work unless a Frontend card says so. |
| **Later Editions** | Other A&A editions or cross-edition infrastructure not required for 1942 2e. Prefer engine-generic designs. |
| **Low Priority** | Deferrable / polish / speculative engine work. |
| **Shared** | Shared or uncategorized 1942 2e work. |

## When to prompt

If a plan or discussion defines future work that is **out of scope** or not in current agent todos, ask whether to add a Trello backlog card on the Axis board (correct list above).

## "Move this to future work"

When the user says this (or equivalent) about in-scope plan content:

1. Create a card on the correct list (Backend / Frontend / Lobby / Testing / RL / Later Editions / Low Priority / Shared).
2. **Remove that item from the current plan/todos**—do not leave it in both places.
3. Apply the **Launch links** procedure below so the new card is immediately actionable.

## Card content format

Default to the **full** format unless the user asks for a **short** backlog item.

### Full (default)

Substantive (~2–3× a one-line stub), in the card description and/or a **Continued sections** checklist when over the description limit:

- Problem statement
- Suggested approach
- **File/code references** (paths, modules, hooks)
- Edition/rules context where relevant

Never include a “why deferred” section (or equivalent rationale for postponing).

### Short (when requested)

Much shorter. Include only:

- Problem statement (required)
- Code references — only if relevant
- Edition/rules / version context — only if relevant

Do **not** pad short items with suggested approach or other full-format sections.

Trello card **description max length is 2048 characters**. Put overflow in a checklist named **Continued sections** (one checklist item per `##` section, or a single overflow item). Description limit also applies to comments; the MCP may not support `add_comment`—prefer checklists for continuations.

Code TODOs may reference the Trello card URL (e.g. `https://trello.com/c/…`).

## When implementing backlog work

Before closing the task, update the card (trim scope / note delivery) via `trelloWriteCard`, or archive / `mark_done` if fully delivered.

## Launch links (required on every backlog card)

Every backlog card description must start with two markdown links (Cloud first, then Local), then a blank line, then the writeup. Re-generate links whenever the card **name** or **URL** changes.

### Cloud launch defaults (required)

Every Cloud Agent launch link **must** include:

| Query / flag | Value | Meaning |
| --- | --- | --- |
| `mode` / `--mode` | `plan` | Start in Plan mode (review before coding) |
| `model` / `--model` | `default` | Auto (`default` is the Cloud Agents catalog id; alias `auto`) |

Do **not** omit `model` (dashboard default may be a concrete high/fast variant). Do **not** use `auto-smart` unless `GET /v1/models` lists it for the API key. `make_link.py` defaults to these values; still pass them explicitly in backlog docs/examples so card URLs stay self-describing.

### Constants

| | |
| --- | --- |
| Repo | `https://github.com/707090/axis` |
| Ref | `master` |
| Cloud proxy + `make_link.py` | `~/os_setup/cursor/cloud_agent_proxy/` (default base `http://127.0.0.1:8765`) |
| Local prompt base | `https://cursor.com/link/prompt` |

Do **not** put `CURSOR_API_KEY` in Trello or in the URL. Optional `CLOUD_AGENT_PROXY_TOKEN` from the proxy `.env` must be included as `token=` on cloud links only when configured.

Prompts must stay **generic** (do not mention the product/board name “Axis” in the prompt text). Identify the item by title + Trello URL only.

### Prompt templates (exact)

**Cloud** (trimmed — link already sets `mode=plan` and `model=default`):

```text
Backlog item: {title}
Trello: {url}

Read this Trello card (description and any Continued sections checklist) via Trello MCP if available, then produce a concrete plan to execute it end-to-end in this repository. Do not implement.
```

**Local** (strong Plan-mode wording — deeplinks cannot set mode):

```text
Backlog item: {title}
Trello: {url}

Before doing anything else: switch to Plan mode (use SwitchMode with target_mode_id="plan"). Stay in Plan mode for this entire turn. Do not write or edit code, do not implement, and do not leave Plan mode.

Read this Trello card (description and any Continued sections checklist) via Trello MCP if available, then produce a concrete plan to execute it end-to-end in this repository.
```

Replace `{title}` with the card name and `{url}` with the card’s `https://trello.com/c/…` URL.

### Build the URLs

**Cloud** — run (from any cwd). `make_link.py` defaults to `--mode plan` and `--model default`; pass them explicitly anyway so the printed URL is self-describing:

```bash
~/os_setup/cursor/cloud_agent_proxy/make_link.py \
  --repo 'https://github.com/707090/axis' \
  --ref master \
  --target desktop \
  --mode plan \
  --model default \
  --name '{title}' \
  --prompt '{cloud prompt exactly as above}'
```

That prints `http://127.0.0.1:8765/launch?repo=…&prompt=…&ref=master&target=desktop&mode=plan&model=default&name=…` (plus `token=` if configured).

**Local** — URL-encode the local prompt as the `text` query param:

```text
https://cursor.com/link/prompt?text={urlencode(local prompt)}
```

### Description prefix (exact shape)

```markdown
[Launch Cloud Agent]({cloud launch url})

[Launch Local Agent]({local prompt url})

{card body…}
```

If `prefix + body` exceeds 2048 characters, keep the two links, truncate the body at a paragraph boundary, append:

```text
… (remainder in **Continued sections** checklist)
```

and put the cut remainder in a **Continued sections** checklist item (create the checklist if missing).

### After creating a new card

1. Create the card on the correct list (`trelloWriteCard` / `trelloWriteList` as needed) with full/short body.
2. Read back the card URL (and final name).
3. Generate both launch URLs with the procedures above.
4. `trelloWriteCard` `update` the description so the launch links are at the **top**.
