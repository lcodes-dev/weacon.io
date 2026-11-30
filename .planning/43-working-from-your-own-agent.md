# Plan 43: working on tasks from your own agent

**Status: in progress**

<!-- Status is one of: planned, in progress, done. Tick each step as it lands; the plan is done when every step is ticked. -->

Goal: a person works on a Weacon task from the agent they already use, such as Claude Code, Codex or Cursor, started in their own terminal or editor. The agent reads the task and its docs, ticks its checks, proposes doc changes, and shows on the task while it works, as a chat's agent does today. Lorenzo asked for this on 30 November, after research on what Weacon has and what is newer than MCP. It needs plan 42, which makes the task's Agent chats tab, the Inbox and My agents.

## Where it starts

- **Weacon already speaks MCP, but only to the agents it starts.** `POST /api/tools` answers seven tools (plans 28, 29 and 34). It opens only with the token of one running turn of a Weacon chat, which the core hands the program it starts. An agent a person starts themselves has no such token, so it can't call them.
- **Plan 28 left this open:** "the same address can later serve other programs a person uses, with a token of the person's". The project's spec in Notion has the same goal: "an MCP endpoint lets other harnesses use Weacon".
- **MCP is still the way in.** Every agent named above can call a remote MCP server over HTTP and sign in to it with OAuth. The research found nothing that replaces MCP for this:
  - Agent Skills teach an agent a procedure, not a way to reach a server.
  - The Agent Client Protocol (ACP) is how an editor drives an agent. It could help the core start more kinds of agent later, but that is a different plan.
  - A2A connects agents across companies' services. It doesn't fit here.
- **MCP's spec of 28 July 2026 has no sessions.** Each request carries what `initialize` used to, and sign-in registers a client from a document at a URL the client gives (a client ID metadata document, CIMD) instead of dynamic registration, which is now deprecated. The tools already keep nothing between two requests, so they need little change.

## What a person does

1. In the menu of the team card, next to Machines, "Connect your agent" shows one command or button per agent, with this server's address in it:
   - Claude Code: `claude mcp add --transport http weacon https://{server}/api/tools`
   - Codex: `codex mcp add weacon --url https://{server}/api/tools`
   - Cursor: an "Add to Cursor" link, which opens Cursor with the server filled in.
2. The first time the agent calls Weacon, it opens the browser on Weacon's sign-in page. If the person isn't signed in, they sign in first, as anywhere in the app.
3. The page asks: "Claude Code wants to work on tasks in {team} for you". It shows the team, and a team switch when the person has more than one. The person picks Allow or Deny.
4. The agent now has the tools for every project of that team, as that person. "Connect your agent" lists each agent let in this way, with when it last called, and "Disconnect" for each one.

## What the agent can do

The seven tools stay as they are, and keep their defaults for a chat's agent. An outside agent has no chat, so it names what it means:

- **A task is named by its key,** as `SF-12`. The key says the project, so `task` and `change_task` need nothing more.
- **A project is named by its key,** in a new `project` argument of `tasks`, `new_task`, `doc`, `propose_doc` and `search_docs`. It is left out for a chat's agent, whose project is the chat's.
- **A new tool, `projects`,** lists the team's projects with their key, name and repository. The agent matches its repository against its own `git remote`, and the server's instructions tell it to do so.

Three new tools put the agent's work on the task, so that the task's Agent chats tab, the Inbox and My agents show it (plan 42):

| Tool | What it does |
| --- | --- |
| `start_work` | Says the agent is working on a task now, given the task's key and the branch it works on, and answers with the work's name, as `SF-12/3` |
| `report` | Says in one line what it is doing now, given the work's name |
| `finish_work` | Says how it went, in a sentence, with the pull request's address if there is one, given the work's name |

- **Work on a task is a chat with no machine.** Each `start_work` makes a new one, so two agents of one person on one task each have their own. It is private to the person and lists as "Claude Code, outside Weacon". Each `report` is a line in it, and `finish_work` ends it with its outcome and pull request. Its Changes tab links the pull request, since Weacon has no copy of the code.
- **Nothing is kept between two requests.** The agent keeps the work's name in its conversation and gives it to `report` and `finish_work`, which find the chat by it and refuse one of another person. That is all MCP's new spec needs.
- **An agent that stops without `finish_work`** leaves its chat working. After two hours with no call for it, the chat shows as stopped, with the time of its last report, and the task no longer counts it as working. A later `report` on it makes it working again.
- **What the agent writes is the person's doing,** as with a chat's agent: a task it makes is asked for by them, and a page it proposes names the agent and the person.
- **How to work a task is told by the server.** The MCP answer that describes the server carries short instructions: find the project with `projects`, read the task, call `start_work`, `report` as it goes, tick the checks it meets, propose a page's change when it changes what the page describes, and call `finish_work` at the end. Each agent shows these to its model, so the person installs nothing else.

## Signing in

The server is its own OAuth server, for MCP clients only, and keeps it small:

- **Where the client looks:** `/.well-known/oauth-protected-resource` names the server as the authorization server for `/api/tools`. `/.well-known/oauth-authorization-server` gives its `authorize`, `token` and `revoke` addresses, and says that it takes client ID metadata documents and PKCE with `S256`. A call to `/api/tools` without a token is answered `401` with a `WWW-Authenticate` header that points to the first address.
- **The client** is the URL of its metadata document. The server fetches it once at `authorize`, over `https` only, following no redirect, and refuses any address that isn't public: the server's own computer, private, link-local, shared (`100.64.0.0/10`) and every other special-use range, checked on the address it connects to. It takes from it the client's name and its redirect addresses. A redirect must be one the document lists. An agent on the person's own computer gets its code back at `http://localhost` or `127.0.0.1`, on any port.
- **Dynamic registration** is built only if one of the three agents still needs it, which the first step finds out.
- **`authorize`** is a page of the web app, behind the person's session. Allow writes a grant: who, which team, which client and when. It sends back a code that is good once, for one minute, and is bound to the PKCE challenge and the redirect.
- **`token`** trades a code for an access token that lasts an hour and a refresh token. A refresh gives a new pair and ends the old refresh token. The server keeps only their hashes, on the grant. It puts its own address in `iss`, and binds the token to `/api/tools`, the resource the client asked for.
- **Disconnecting**, and `revoke`, delete the grant, so its tokens stop working at the next call. Leaving the team, or deleting the account, does the same.
- **The caller.** `/api/tools` finds the caller from a turn's token first, as today, then from an access token. An access token gives the person, the team and the client's name as the agent. It gives no project, chat or task.

## What changes for safety

- **A token in a person's agent opens what that person can do in the team,** apart from deleting and giving tasks to people, which no agent does. A repository's text that misleads the agent can so make and change tasks, and propose docs, in any project of the team. It can't change a page, delete anything or read another person's chat. That is no worse than what a chat's agent can do, and the grant can be disconnected.
- **The access token lives in the agent's own settings,** where the agent keeps its other sign-ins. Weacon reads it on each call to `/api/tools` and keeps only its hash.
- **The `authorize` page** is a page of Weacon's own address, posts with the session's cookie, and is checked like every other form.

## Where the code goes

| Where | What |
| --- | --- |
| `apps/server/src/oauth.rs` | The two metadata addresses, `authorize`, `token` and `revoke`; fetching a client's document |
| `apps/server/src/tools.rs` | The caller from an access token; `project` in the tools; `projects`, `start_work`, `report` and `finish_work`; the server's instructions; requests without `initialize` |
| `apps/server/src/db.rs` and a migration | The grants; a chat with no machine and its outcome |
| `apps/web/src/` | "Connect your agent", the Allow page, and an outside chat in a task's Agent chats |
| `docs/architecture.md` | Signing in an outside agent, its tools, and the chat it works in |

## Tests

- In `apps/server/tests/`, as a browser and an agent would:
  - the sign-in from start to end: the metadata, `authorize` with a signed-in person and a client document served by the test, the code traded for tokens with PKCE, a refresh, and `revoke`;
  - a wrong PKCE verifier, a used code, a redirect the document doesn't list, and an ended refresh token are refused;
  - a client document on `http`, behind a redirect, or at a loopback, private or shared address is refused;
  - with an access token each tool works on the project or task it names, and a project of another team isn't found;
  - `start_work`, `report` and `finish_work` make, add to and end a chat on the task; a second `start_work` makes a second chat, and finishing one leaves the other working; a work of another person is refused;
  - a chat with no call for two hours shows as stopped, and a `report` makes it working again;
  - after disconnecting, the token is refused;
  - a request with no `initialize` before it is answered.
- That each real agent signs in, follows the instructions and calls the tools can only be checked by hand.

## Steps

- [ ] Try Claude Code, Codex and Cursor against a stand-in server: which MCP version each sends, whether each signs in with a client document or only with dynamic registration, and whether each shows the server's instructions to its model
  - Claude Code 2.1 was tried against a local server on 30 November: it finds the sign-in from the `401`, and gives its client document, `https://claude.ai/oauth/claude-code-client-metadata`, with redirects at `http://localhost/callback` and `http://127.0.0.1/callback`. Codex and Cursor couldn't be tried in the cloud, and both were last known to register dynamically, so dynamic registration is built too. Left: Codex and Cursor, and whether each shows the instructions.
- [x] Server: the grants, the OAuth addresses and the `authorize` page, with their tests
- [x] Server: the tools for an access token, `projects` and `project`, and the server's instructions, with their tests
- [x] Server and web app: `start_work`, `report` and `finish_work`, and an outside chat in a task's chats and the sidebar
- [ ] An outside chat in the Inbox and My agents, and private to its person, which come with plan 42
- [x] Web app: "Connect your agent", with each agent's command and Disconnect, next to Machines in today's sidebar until plan 42 makes the team card's menu
- [x] Docs: `docs/architecture.md`
- [ ] Checked by hand on ContentWrite, with each of the three agents: it signs in, finds the project from its repository, works a task through to a pull request, and shows on the task while it works
