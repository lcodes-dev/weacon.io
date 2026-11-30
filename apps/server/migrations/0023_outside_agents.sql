-- A person's own agent, outside Weacon, let in to work on a team's tasks for them. The server
-- keeps only hashes of its code and tokens.
CREATE TABLE agent_grants (
    id TEXT NOT NULL PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    team_id TEXT NOT NULL REFERENCES teams (id) ON DELETE CASCADE,
    -- The address of the client's metadata document, or the id it was registered with.
    client_id TEXT NOT NULL,
    client_name TEXT NOT NULL,
    -- Until the code is traded for tokens: the PKCE challenge and the address the code went to.
    code_hash TEXT UNIQUE,
    code_expires_at INTEGER,
    code_challenge TEXT,
    redirect_uri TEXT,
    access_hash TEXT UNIQUE,
    access_expires_at INTEGER,
    refresh_hash TEXT UNIQUE,
    used_at INTEGER,
    created_at INTEGER NOT NULL
) STRICT;

CREATE INDEX agent_grants_user ON agent_grants (user_id);

-- A client that registered itself, for an agent that has no metadata document.
CREATE TABLE agent_clients (
    id TEXT NOT NULL PRIMARY KEY,
    name TEXT NOT NULL,
    -- JSON list.
    redirect_uris TEXT NOT NULL,
    created_at INTEGER NOT NULL
) STRICT;

-- An outside agent's work on a task is a chat with no machine, named by its task and number, as SF-12/3.
ALTER TABLE chats ADD COLUMN outside INTEGER NOT NULL DEFAULT 0;
ALTER TABLE chats ADD COLUMN work_number INTEGER;
ALTER TABLE chats ADD COLUMN reported_at INTEGER;
ALTER TABLE chats ADD COLUMN outcome TEXT;
