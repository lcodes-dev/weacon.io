//! The tools an agent has for its project's tasks and docs, which it reads and proposes
//! changes to. The program of a chat's agent calls them here while its turn runs, and an agent
//! a person runs outside Weacon once they let it in, as the Model Context Protocol has it: one
//! JSON-RPC request in and one answer out. For the team's own agent the server runs them itself.

use axum::Json;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, header::AUTHORIZATION};
use axum::response::{IntoResponse, Response};
use serde_json::{Value, json};

use crate::db::{self, Caller, Grant, Task, TaskFields};
use crate::teams::refused;
use crate::{ApiError, AppState, live, oauth, search, tasks};

const INSTRUCTIONS: &str = "Weacon holds your team's tasks and docs. To work on a task:
1. Find your project: call `projects` and match its repository to your `git remote`.
2. Read the task with `task`, and the pages of the docs it touches with `doc`.
3. Call `start_work` with the task and your branch, and keep the work's name it answers.
4. As you go, `report` in one line what you are doing now.
5. Tick each check of the task you meet, with `change_task`.
6. When you change what a page of the docs describes, propose its new text with `propose_doc`.
7. At the end, call `finish_work` with how it went, and the pull request's address if you opened one.";

/// What each tool is called, what it does and what it takes. An agent `outside` Weacon names
/// the project and task it means, and has the tools to show its work on a task.
pub fn tools(outside: bool) -> Value {
    let text = json!({"type": "string"});
    let name = json!({"type": "string", "description": "As SF-12. Left out, it is the task your chat is for, if it is for one."});
    let checks = json!({
        "type": "array",
        "description": "What it is done when: the whole list, each with whether it is done. To tick one, send the list with that one done.",
        "items": {"type": "object", "properties": {"text": text, "done": {"type": "boolean"}}, "required": ["text", "done"]},
    });
    let tool = |name: &str, does: &str, takes: Value, needs: &[&str]| json!({"name": name, "description": does, "inputSchema": {"type": "object", "properties": takes, "required": needs}});
    let mut tools = vec![
        tool(
            "tasks",
            "Lists this project's tasks: name, status, title and owner.",
            json!({}),
            &[],
        ),
        tool(
            "task",
            "Reads one task: its text, what it is done when, and the pages of the docs it touches.",
            json!({"name": name}),
            &[],
        ),
        tool(
            "new_task",
            "Makes a task in this project, asked for by the person you work for.",
            json!({"title": text, "text": text, "checks": checks}),
            &["title"],
        ),
        tool(
            "change_task",
            "Changes what it is given of a task and leaves the rest.",
            json!({"name": name, "title": text, "text": text, "status": {"enum": tasks::STATUSES}, "checks": checks}),
            &[],
        ),
        tool(
            "doc",
            "Reads a page of this project's docs by its title.",
            json!({"title": text}),
            &["title"],
        ),
        tool(
            "propose_doc",
            "Proposes a new text for a page of this project's docs, or a new page, when a page is wrong or you changed the code it describes. Nothing changes until a person of the team accepts it. Read the page with the doc tool first, and give its whole new text.",
            json!({
                "title": {"type": "string", "description": "The page's title. One that no page has makes a new page."},
                "markdown": {"type": "string", "description": "The page's whole text, in Markdown."},
                "reason": {"type": "string", "description": "Why, in a sentence."},
                "section": {"enum": ["works", "built"], "description": "For a new page: how the product works for its users, or how it is built. Left out, built."},
            }),
            &["title", "markdown", "reason"],
        ),
        tool(
            "search_docs",
            "Finds what this project's docs say about something: the parts of its pages nearest in meaning, each with the files its page was written from.",
            json!({"about": text}),
            &["about"],
        ),
    ];
    if !outside {
        return Value::Array(tools);
    }
    // With no chat, a task is always named, and a project too where no task says it.
    let task = json!({"type": "string", "description": "As SF-12."});
    let project = json!({"type": "string", "description": "The project's key, as the projects tool lists it."});
    for tool in &mut tools {
        let named_task = matches!(tool["name"].as_str(), Some("task" | "change_task"));
        let takes = &mut tool["inputSchema"];
        let (needs, given) = if named_task {
            ("name", &task)
        } else {
            ("project", &project)
        };
        takes["properties"][needs] = given.clone();
        if let Some(required) = takes["required"].as_array_mut() {
            required.push(needs.into());
        }
    }
    let work = json!({"type": "string", "description": "The work's name, as start_work gave it: SF-12/3."});
    tools.extend([
        tool(
            "projects",
            "Lists the team's projects: key, name and GitHub repository. Find yours by matching the repository to your git remote.",
            json!({}),
            &[],
        ),
        tool(
            "start_work",
            "Says that you start working on a task now, which shows on the task. Answers with the work's name, which report and finish_work take.",
            json!({"name": task, "branch": {"type": "string", "description": "The git branch you work on."}}),
            &["name", "branch"],
        ),
        tool(
            "report",
            "Says in one line what you are doing now on a work you started.",
            json!({"work": work, "text": text}),
            &["work", "text"],
        ),
        tool(
            "finish_work",
            "Ends a work you started, with how it went in a sentence, and the pull request's address if you opened one.",
            json!({"work": work, "outcome": text, "pull_request": {"type": "string", "description": "The pull request's https address."}}),
            &["work", "outcome"],
        ),
    ]);
    Value::Array(tools)
}

/// Who calls: the agent of a chat's running turn, or an agent outside Weacon that a person let in.
enum Calling {
    Chat(Caller),
    Outside(Grant),
}

pub async fn call(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<Value>,
) -> Response {
    let token = headers
        .get(AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .unwrap_or_default();
    let calling = match db::caller(&state.pool, token).await.ok().flatten() {
        Some(caller) => Calling::Chat(caller),
        None => match oauth::grant(&state, token).await {
            Some(grant) => Calling::Outside(grant),
            None => return oauth::sign_in_first(&state),
        },
    };
    let (id, params) = (&request["id"], &request["params"]);
    // Something the program only lets us know.
    if id.is_null() {
        return StatusCode::ACCEPTED.into_response();
    }
    let outside = matches!(calling, Calling::Outside(_));
    let instructions = outside.then_some(INSTRUCTIONS);
    let server = json!({"name": "weacon", "version": env!("CARGO_PKG_VERSION")});
    let mut result = match request["method"].as_str() {
        // As clients before MCP's spec of 28 July 2026 begin. Nothing is kept for later requests.
        Some("initialize") => json!({
            "protocolVersion": params["protocolVersion"],
            "capabilities": {"tools": {}},
            "serverInfo": server,
            "instructions": instructions,
        }),
        Some("server/discover") => json!({
            "supportedVersions": SUPPORTED_VERSIONS,
            "capabilities": {"tools": {}},
            "instructions": instructions,
        }),
        Some("tools/list") => json!({"tools": tools(outside)}),
        Some("tools/call") => {
            let name = params["name"].as_str().unwrap_or_default();
            let given = &params["arguments"];
            let done = match &calling {
                Calling::Chat(caller) => tool(&state, caller, name, given).await,
                Calling::Outside(grant) => outside_tool(&state, grant, name, given).await,
            };
            let failed = done.is_err();
            let text = done.unwrap_or_else(|ApiError(_, why)| why);
            json!({"content": [{"type": "text", "text": text}], "isError": failed})
        }
        _ => {
            let error = json!({"code": -32601, "message": "Method not found"});
            return Json(json!({"jsonrpc": "2.0", "id": id, "error": error})).into_response();
        }
    };
    result["resultType"] = "complete".into();
    result["_meta"] = json!({"io.modelcontextprotocol/serverInfo": server});
    Json(json!({"jsonrpc": "2.0", "id": id, "result": result})).into_response()
}

const SUPPORTED_VERSIONS: [&str; 3] = ["2026-07-28", "2025-11-25", "2025-06-18"];

/// Runs a tool for an agent outside Weacon, in the project that it names.
async fn outside_tool(
    state: &AppState,
    grant: &Grant,
    name: &str,
    given: &Value,
) -> Result<String, ApiError> {
    let projects = db::projects(&state.pool, &grant.team_id).await?;
    match name {
        "projects" => {
            let line = |project: &db::Project| {
                let repo = project.repo.as_deref().unwrap_or("no repository");
                format!("{} · {} · {repo}", project.key, project.name)
            };
            return Ok(projects.iter().map(line).collect::<Vec<_>>().join("\n"));
        }
        "report" => return report(state, grant, given).await,
        "finish_work" => return finish_work(state, grant, given).await,
        _ => {}
    }
    // A task's name says its project, as SF in SF-12.
    let key = match given["name"].as_str() {
        Some(task) => task.rsplit_once('-').map_or(task, |(key, _)| key),
        None => given["project"].as_str().unwrap_or_default(),
    };
    let project = projects
        .iter()
        .find(|project| project.key.eq_ignore_ascii_case(key.trim()));
    let project = project.ok_or_else(|| {
        refused(format!(
            "No project is called {key}. Call projects to see them"
        ))
    })?;
    let caller = Caller {
        chat_id: None,
        team_id: grant.team_id.clone(),
        project_id: project.id.clone(),
        key: project.key.clone(),
        user_id: grant.user_id.clone(),
        task_id: None,
        agent: grant.client_name.clone(),
    };
    match name {
        "start_work" => start_work(state, grant, &caller, given).await,
        _ => tool(state, &caller, name, given).await,
    }
}

/// Starts an agent's work on a task, as a chat with no machine that shows on the task.
async fn start_work(
    state: &AppState,
    grant: &Grant,
    caller: &Caller,
    given: &Value,
) -> Result<String, ApiError> {
    let branch = given["branch"].as_str().unwrap_or_default().trim();
    if branch.is_empty() {
        return Err(refused("Give the branch you work on"));
    }
    let tasks = db::tasks(&state.pool, &caller.team_id, &caller.project_id).await?;
    let task = named(&tasks, caller, &given["name"])?;
    let (chat, number) =
        db::start_work(&state.pool, task, &caller.project_id, grant, branch).await?;
    live::chat(state, &chat).await;
    live::team(state, &caller.team_id, "chats").await;
    Ok(format!(
        "Started {key}-{task}/{number}. Give that name to report and finish_work.",
        key = caller.key,
        task = task.number
    ))
}

/// Adds what the agent says it is doing now to its work.
async fn report(state: &AppState, grant: &Grant, given: &Value) -> Result<String, ApiError> {
    let work = own_work(state, grant, given).await?;
    let text = said(given, "text");
    if text.is_empty() {
        return Err(refused("Say what you are doing"));
    }
    db::report_work(&state.pool, &work.chat_id, &text).await?;
    shown(state, grant, &work).await;
    Ok("Reported.".into())
}

/// Ends the agent's work with how it went, and its pull request if it opened one.
async fn finish_work(state: &AppState, grant: &Grant, given: &Value) -> Result<String, ApiError> {
    let work = own_work(state, grant, given).await?;
    let outcome = said(given, "outcome");
    if outcome.is_empty() {
        return Err(refused("Say how it went"));
    }
    let pull_url = said(given, "pull_request");
    let pull = if pull_url.is_empty() {
        None
    } else {
        let number = pull_number(&pull_url);
        let number = number.ok_or_else(|| refused("That isn't a pull request's https address"))?;
        Some((number, pull_url.as_str()))
    };
    db::finish_work(&state.pool, &work.chat_id, &outcome, pull).await?;
    shown(state, grant, &work).await;
    Ok("Finished.".into())
}

/// The work named in `work`, as SF-12/3, when it is of the agent's own person.
async fn own_work(state: &AppState, grant: &Grant, given: &Value) -> Result<db::Work, ApiError> {
    let name = said(given, "work");
    let unknown = || {
        refused(format!(
            "There is no work {name}. start_work gives its name, as SF-12/3"
        ))
    };
    let (task, work_number) = name.split_once('/').ok_or_else(unknown)?;
    let (key, task_number) = task.rsplit_once('-').ok_or_else(unknown)?;
    let (Ok(task_number), Ok(work_number)) = (task_number.parse(), work_number.parse()) else {
        return Err(unknown());
    };
    let work = db::work(&state.pool, &grant.team_id, (key, task_number, work_number)).await?;
    let work = work.ok_or_else(unknown)?;
    if work.user_id != grant.user_id {
        return Err(refused(format!("{name} is someone else's work")));
    }
    Ok(work)
}

async fn shown(state: &AppState, grant: &Grant, work: &db::Work) {
    live::chat(state, &work.chat_id).await;
    live::team(state, &grant.team_id, "chats").await;
}

fn said(given: &Value, field: &str) -> String {
    given[field].as_str().unwrap_or_default().trim().to_owned()
}

/// A pull request's number, from its address, as https://github.com/owner/name/pull/12.
fn pull_number(url: &str) -> Option<i64> {
    let path = url.strip_prefix("https://")?;
    let (_, number) = path.trim_end_matches('/').rsplit_once("/pull/")?;
    number.parse().ok()
}

/// The task named in `name`, as SF-12 or 12, or the chat's own.
fn named<'a>(tasks: &'a [Task], caller: &Caller, name: &Value) -> Result<&'a Task, ApiError> {
    let found = match name.as_str() {
        Some(name) => {
            let number = name
                .rsplit('-')
                .next()
                .and_then(|number| number.trim().parse().ok());
            tasks.iter().find(|task| Some(task.number) == number)
        }
        None => tasks
            .iter()
            .find(|task| Some(&task.id) == caller.task_id.as_ref()),
    };
    found.ok_or_else(|| match name.as_str() {
        Some(name) => refused(format!("This project has no task {name}")),
        None => refused("Name the task, as the tasks tool lists them"),
    })
}

/// What an agent gave for a task, read as a person's request is. An agent gives a task to
/// nobody and doesn't say which pages it touches.
fn fields(given: &Value) -> Result<TaskFields, ApiError> {
    let read = serde_json::from_value::<TaskFields>(given.clone());
    let fields = read.map_err(|error| refused(format!("That can't be read as a task: {error}")))?;
    Ok(TaskFields {
        owner_id: None,
        docs: None,
        ..fields
    })
}

pub async fn tool(
    state: &AppState,
    caller: &Caller,
    name: &str,
    given: &Value,
) -> Result<String, ApiError> {
    let pool = &state.pool;
    let place = (caller.team_id.as_str(), caller.project_id.as_str());
    let tasks = async || db::tasks(pool, place.0, place.1).await;
    // Says in the agent's chat, if it has one, what it did to a task, and answers the agent.
    let wrote = async |id: &str, number: i64, title: &str, made: bool| {
        let name = format!("{}-{number}", caller.key);
        let body =
            json!({"kind": "task", "task_id": id, "name": format!("{name} {title}"), "made": made});
        if let Some(chat) = &caller.chat_id {
            db::note_chat(pool, chat, &body).await?;
            live::chat(state, chat).await;
        }
        Ok(format!("{} {name}.", if made { "Made" } else { "Changed" }))
    };
    let nobody = |owner: &Option<String>| owner.clone().unwrap_or("nobody".into());
    match name {
        "tasks" => {
            let line = |task: &Task| {
                let (number, owner) = (task.number, nobody(&task.owner));
                format!(
                    "{}-{number} · {} · {} · {owner}",
                    caller.key, task.status, task.title
                )
            };
            Ok(tasks()
                .await?
                .iter()
                .map(line)
                .collect::<Vec<_>>()
                .join("\n"))
        }
        "task" => {
            let tasks = tasks().await?;
            let task = named(&tasks, caller, &given["name"])?;
            let docs = db::docs(pool, place.1).await?;
            let pages = docs.iter().filter(|doc| task.docs.contains(&doc.id));
            let pages = pages.map(|doc| format!("{}{}", doc.title, written_from(&doc.files)));
            let checks = task.checks.iter().enumerate().map(|(place, check)| {
                format!(
                    "{}. [{}] {}",
                    place + 1,
                    if check.done { "x" } else { " " },
                    check.text
                )
            });
            Ok(format!(
                "{}-{} {}\nStatus: {} · Owner: {}\n\n{}\n\nDone when:\n{}\n\nDocs it touches, each read with the doc tool: {}",
                caller.key,
                task.number,
                task.title,
                task.status,
                nobody(&task.owner),
                task.text,
                checks.collect::<Vec<_>>().join("\n"),
                pages.collect::<Vec<_>>().join("; "),
            ))
        }
        "new_task" => {
            let fields = fields(given)?;
            let title = fields.title.clone().unwrap_or_default();
            let (id, number) = tasks::made(
                state,
                place,
                &caller.user_id,
                caller.chat_id.as_deref(),
                fields,
            )
            .await?;
            wrote(&id, number, title.trim(), true).await
        }
        "change_task" => {
            let tasks = tasks().await?;
            let task = named(&tasks, caller, &given["name"])?;
            let fields = tasks::changed(state, place, &task.id, fields(given)?).await?;
            let title = fields.title.as_ref().unwrap_or(&task.title);
            wrote(&task.id, task.number, title, false).await
        }
        "search_docs" => {
            let about = given["about"].as_str().unwrap_or_default();
            let parts = search::search(state, place.1, about).await?;
            let shown = parts.iter().take(5).map(|part| {
                // A part's first line is its page's title.
                let text = part.text.split_once('\n').map_or("", |(_, text)| text);
                format!(
                    "# {}{}\n\n{}",
                    part.title,
                    written_from(&part.files),
                    text.trim()
                )
            });
            Ok(shown.collect::<Vec<_>>().join("\n\n---\n\n"))
        }
        "doc" => {
            let docs = db::docs(pool, place.1).await?;
            let title = given["title"].as_str().unwrap_or_default().trim();
            match docs
                .iter()
                .find(|doc| doc.title.eq_ignore_ascii_case(title))
            {
                Some(doc) => Ok(format!("# {}\n\n{}", doc.title, doc.markdown)),
                None => {
                    let titles: Vec<&str> = docs.iter().map(|doc| doc.title.as_str()).collect();
                    Err(refused(format!(
                        "No page is called that. The pages are: {}",
                        titles.join("; ")
                    )))
                }
            }
        }
        "propose_doc" => {
            let said = |name: &str| given[name].as_str().unwrap_or_default().trim();
            let (title, markdown, reason) = (said("title"), said("markdown"), said("reason"));
            if title.is_empty() || markdown.is_empty() || reason.is_empty() {
                return Err(refused(
                    "A proposal needs the page's title, its text and why",
                ));
            }
            let docs = db::docs(pool, place.1).await?;
            let page = docs
                .iter()
                .find(|doc| doc.title.eq_ignore_ascii_case(title));
            // The doc tool shows a page under its title, which isn't part of its text.
            let headed = markdown.split_once('\n').filter(|(first, _)| {
                let first = first.strip_prefix("# ").unwrap_or_default().trim();
                first.eq_ignore_ascii_case(title)
            });
            let markdown = headed.map_or(markdown, |(_, text)| text.trim());
            if page.is_some_and(|page| page.markdown.trim() == markdown) {
                return Err(refused("That is the page's text already"));
            }
            let section = match (page, said("section")) {
                (Some(page), _) => &page.section,
                (None, "works") => "works",
                (None, _) => "built",
            };
            let title = page.map_or(title, |page| &page.title);
            db::propose(pool, caller, page, section, title, markdown, reason).await?;
            live::team(state, place.0, "docs").await;
            if let Some(chat) = &caller.chat_id {
                let body = json!({"kind": "proposal", "title": title, "new": page.is_none()});
                db::note_chat(pool, chat, &body).await?;
                live::chat(state, chat).await;
            }
            Ok(format!(
                "Proposed. \"{title}\" changes when a person of the team accepts it on the docs page."
            ))
        }
        _ => Err(refused("There is no such tool")),
    }
}

/// The files a page was written from, which is where the code it describes is; `files` is their JSON list.
fn written_from(files: &str) -> String {
    let files: Vec<String> = serde_json::from_str(files).unwrap_or_default();
    match files.is_empty() {
        true => String::new(),
        false => format!(" (written from {})", files.join(", ")),
    }
}
