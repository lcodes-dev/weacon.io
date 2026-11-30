# Plan 42: the new design

**Status: planned**

<!-- Status is one of: planned, in progress, done. Tick each step as it lands; the plan is done when every step is ticked. -->

Goal: the web app follows the new `.planning/reference_ui.html`, which Lorenzo approved on 30 November after eleven rounds of review. It replaces the reference that plan 40 followed. The new reference changes how a person moves around, where agent chats live, who reads them, how projects are made and shown, how docs are changed, and how the app looks. This plan describes each flow and lists the steps to build it. The reference's "About" button sums it up, and everything in it is clickable.

## Moving around

- **The project filter replaces "the open project".** Projects are a filter for Tasks and Docs, not a place you are in. It is a multi-select at the top of the sidebar and starts on all projects. Each row has its count of open tasks and working agents, "Only" to show that project alone, and a gear that opens the project's page. At the bottom of the menu are "All projects" (the projects page) and "New project".
- **The sidebar, top to bottom:**
  1. The logo, with Search (⌘K) beside it.
  2. The filter.
  3. Inbox, Tasks and Docs.
  4. My agents: your agent chats that are still running.
  5. Weacon: your own chat with the team's agent.
  6. Groups.
  7. Direct.
  8. At the bottom, a card with the team and you, which opens the team switch, Projects, Team settings, Machines and Sign out.

  There is no "+" beside the logo. Each section has its own "+", and ⌘K finds every "New…" action.
- **Search (⌘K)** finds projects, tasks, people and groups, and offers "New task with an agent", "New group", "New message" and "Ask Weacon: …" with what was typed.
- **Every row in the sidebar starts with a 26px slot**, so that every label lines up on one edge. The slot holds the icon, the agent's tile with its status dot, `#`, or the avatar.
- **Direct and Groups are listed apart.** A direct chat is still a group of two underneath, as plan 31 has it.

## Inbox

The home page. It lists what is open for you, however old, so it has no date.

- **Needs you:**
  - an agent of yours waiting for permission, answered in place (Allow once, Always allow, Deny);
  - a teammate asking to read one of your agent chats (Share, Decline);
  - a mention in a group;
  - doc changes waiting for review, as one card with their count.
- **My agents:** your running agent chats, with what each is doing now.
- **My tasks, every project:** your open tasks, whatever the filter says.

## Tasks and their agents

- **The tasks page** has a list or a board, "All" or "Mine", and "New task". The list shows the project's tile when the filter holds more than one project, the agents working on each task, its status and its owner.
- **A task has three tabs:**
  - **Overview:** the brief, the checks, the agents on the task, and the task's fields on the side (status, owner, project, doc, branch, PR). Its project opens the project's page.
  - **Agent chats:** every chat on the task, with its owner, machine, state and outcome.
  - **Changes:** the files changed across the task's chats, with their diff.
- **An agent chat lives in its task and is private to who started it.** This reverses plan 21's "the project's other members can read it". A teammate sees the chat's status, outcome and changes, and "Ask to read". The owner gets the request in their Inbox and shares the chat or declines. A shared chat is read only, and its header says who it is shared with.
- **"Start an agent"** opens one dialog with the task (or a new task's title and project), the agent, the machine and the first message. It says that only you will see the chat.
- **The chat page** keeps Changes, PR and Preview in a side panel. On a phone they become a "Chat / Changes" switch.

## Chats

- **Weacon, one to one.** Each person has a chat of their own with the team's agent, private to them, with suggested questions. This reverses plan 33's "in groups only". `@weacon` in a group stays as it is.
- **Groups** show `#`, their project or how many people are in them, and a dot while unread. "New group" asks for an optional name, the people, and a project or none.
- **Direct** shows the person, their last message and an unread count. "New message" picks one person.

## Projects

- **Every project is visible to the whole team.** There are no members per project.
- **The projects page** shows a card per project, with its repository (or "No repository"), the health of its docs and its open tasks, then "New project".
- **New project is a guided flow:**
  1. **Repository:** search the team's repositories, or pick "No repository".
  2. **Name, key and colour,** filled in from the repository.
  3. **Branches to map, and automatic docs** on or off.

  A project with no repository has only the first two steps. It has no code map and no automatic docs, and its pages are written by hand. A repository can be connected later in Settings. After "Create", the project's page opens while its map is made.
- **A project's page has three tabs:**
  - **Overview:**
    - a header with the repository, branches and health of its docs;
    - four counts: open tasks, agents working, doc pages, and files mapped;
    - its open tasks;
    - a live thumbnail of the code map;
    - the docs panel: the status of the docs, "Update docs" and the list of pages, with no box to ask the writer;
    - the agents working on it.

    It has no setup box, no defaults and no "new task with an agent".
  - **Code map:** the app's circle-packing graph (`CodeGraph`), filling the page:
    - the branch and the trail of folders float at the top left;
    - zoom in, zoom out, fit and a legend toggle float at the top right;
    - a file's details open in a small card at the bottom right that can be closed;
    - on a phone, the details card sits at the bottom.
  - **Settings,** saved as you type: name, key and colour; the repository; the branches to map; and, for the owner, delete.

## Docs

Most of this was built by plans 14, 15, 16 and 34. What changes is where it sits, and how a change is asked of an agent.

- **The docs page** has the User docs and Technical tabs, with the pages grouped by project when the filter holds more than one. Each page has a handle to reorder it. "New page" opens the editor.
- **A page** shows its project, its tab, the files it was written from, and who last edited it. It has four actions: Edit, Change with Weacon, History, and Share (on user docs only).
- **Editing:** the editor with its toolbar, then a diff before saving. After the save, "Checking against the code" shows, then any note that quotes a sentence the code contradicts, with its `path:line`, and offers to use what the code says or to dismiss the note.
- **Proposals** have a "Proposals to review" entry in the page list, with their count. Each is reviewed as a diff, block by block, with "Accept all" and "Reject". It says who proposed it and from where, with a link back:
  - an agent's chat, by its task;
  - Weacon, from a group or from your Weacon chat;
  - the writer, from "Update docs", which can propose a new page.
- **"Change with Weacon"** opens your Weacon chat about the page, with the page as a chip above the composer. What you ask comes back as a proposal, never as a silent edit. This replaces plan 15's one-shot box for asking the writer.
- **On a phone** the list of pages and a page are two screens, with a back link. Tasks and Docs share a switch at the top of the Tasks tab.

## Look

- **Warm blacks and greys.** Colour is kept for:
  - what is active;
  - what needs you: the waiting agent, its card, unread counts;
  - project colours.

  Everything else is neutral: icons, Weacon, working agents, "In progress", "Done". People keep their avatar colours.
- **The logo keeps its own colours,** ember and violet, in light and dark.
- **Anything selected is frosted glass:** translucent, blurred, with a hairline edge and a soft lift. That covers:
  - the current page in the sidebar, whose icon turns ember;
  - the selected tab or toggle;
  - the chosen menu row;
  - the open doc;
  - the phone's current tab.
- **The page is a rounded panel** inset from the window on the sidebar's colour, with a hairline edge and a soft shadow. There is no background gradient.
- **Cards** are frosted. In light mode they lose their border and rest on a soft shadow.
- **Shape:** radii of 7, 10, 14 and 20px; rows 38px tall in the sidebar and 40px in menus; 17px icons.
- **Small motion:**
  - the logo's rings slide apart on hover;
  - an agent waiting for you pings;
  - cards light up softly under the pointer;
  - a page rises in when opened;
  - menus and dialogs pop in;
  - a primary button catches a sheen on hover.

  All of it stops under `prefers-reduced-motion`.
- **Light and dark** follow the system.
- **The tokens** are the reference's `[data-skin=ember]` blocks. A few base colours are set per mode, and the tints are mixed from them with `color-mix`. They become Tailwind's theme.

## Phones

Below 720px wide:

- **Bottom tabs:** Inbox, Tasks, Chats and Weacon. They replace plan 40's drawer.
- **The top bar** holds the filter, Search, New, and the team tile, which opens the team and account menu.
- **A chat, group or direct message** takes the whole screen, with a back button and no tabs.
- **Menus and dialogs open as sheets** from the bottom.
- **Plan 40's rules stay:** everything you tap is at least 44px tall, inputs are 16px, the composer stays above the home bar, and nothing scrolls sideways.

## Where this needs the server

- **Inbox:** one request that gathers what needs you, your running agent chats and your open tasks.
- **Private agent chats:**
  - only the owner and the people they shared with can read a chat;
  - a table of read requests, with ask, share, decline and stop sharing;
  - every route that reads a chat checks who may read it;
  - a task's Agent chats and Changes show the status, outcome and changes of every chat on it to the whole team.
- **Weacon, one to one:** one chat per person with `@weacon`'s tools, stored like a group's messages, plus the page it is about when there is one.
- **Projects as a filter:** the routes for tasks and docs take several project ids.
- **New project without a repository,** and a repository connected later.

## Checks

- The server's tests cover each part above: who can read a private chat, before and after sharing; a read request; Weacon's own chat; tasks and docs for several projects; a project made without a repository.
- `apps/web/e2e/phone.test.ts` moves to the bottom tabs and the sheets. It still checks that nothing scrolls sideways and that every target is 44px tall.
- Screenshots before and after, desktop and phone, light and dark, in each pull request.

## Steps

- [ ] The look: the tokens in Tailwind's theme, the inset page panel, frosted selection, the logo's fixed colours, light and dark from the system
- [ ] The sidebar: Search with ⌘K beside the logo, the 26px slots, My agents, Weacon, Groups and Direct, and the team card with its menu
- [ ] The project filter: multi-select, all projects first, Only and the gear; tasks and docs routes take several projects
- [ ] Inbox
- [ ] Private agent chats: who can read, read requests, sharing; the task's Agent chats and Changes tabs; "Start an agent"
- [ ] Weacon's one-to-one chat, with a page as context
- [ ] Projects: the projects page, guided "New project" with or without a repository, and the project page's Overview, Code map and Settings
- [ ] Docs: the page list with proposals, the page's actions, and "Change with Weacon" through the Weacon chat
- [ ] Phones: bottom tabs, top bar, sheets; the phone check updated
- [ ] `docs/architecture.md` describes the new navigation and who reads a chat; `improvements.md` drops the sidebar's missing search
