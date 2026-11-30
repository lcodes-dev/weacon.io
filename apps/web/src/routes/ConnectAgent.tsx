import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query"
import { api, type ConnectedAgent } from "../api"

/** The page at `/settings/agents`: how to let the agent you already use work on the team's tasks, and the agents let in. */
export function ConnectAgent() {
  const queryClient = useQueryClient()
  const connected = useQuery({ queryKey: ["agents"], queryFn: () => api<ConnectedAgent[]>("GET", "/agents") })
  const disconnect = useMutation({
    mutationFn: (id: string) => api("DELETE", `/agents/${id}`),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: ["agents"] }),
  })
  const tools = `${location.origin}/api/tools`
  const cursor = `cursor://anysphere.cursor-deeplink/mcp/install?name=weacon&config=${btoa(JSON.stringify({ url: tools }))}`
  return (
    <div className="page">
      <h1>Connect your agent</h1>
      <p className="text-ink2">
        Work on the team's tasks from Claude Code, Codex or Cursor, started in your own terminal or editor. The first time it calls Weacon, it opens this
        browser to ask you which team it works in.
      </p>
      <h2>Claude Code</h2>
      <Command text={`claude mcp add --transport http weacon ${tools}`} />
      <h2>Codex</h2>
      <Command text={`codex mcp add weacon --url ${tools}`} />
      <h2>Cursor</h2>
      <a className="btn self-start" href={cursor}>
        Add to Cursor
      </a>
      <h2>Connected</h2>
      {connected.data?.length === 0 && <p className="text-ink2">No agent yet.</p>}
      {disconnect.error && <p className="text-acc">{disconnect.error.message}</p>}
      {connected.data?.map((agent) => (
        <div key={agent.id} className="flex items-center gap-2 rounded-lg border border-line p-3">
          <span className="flex min-w-0 flex-1 flex-col">
            <span className="font-medium">
              {agent.name} · {agent.team}
            </span>
            <span className="lbl">{agent.used_at ? `last called ${new Date(agent.used_at * 1000).toLocaleString()}` : "not called yet"}</span>
          </span>
          <button className="btn btn-sm" disabled={disconnect.isPending} onClick={() => disconnect.mutate(agent.id)}>
            Disconnect
          </button>
        </div>
      ))}
    </div>
  )
}

function Command({ text }: { text: string }) {
  return (
    <div className="flex items-center gap-2">
      <code className="min-w-0 flex-1 overflow-x-auto rounded-lg border border-line bg-sur px-3 py-2 font-mono text-[12px] whitespace-nowrap">{text}</code>
      <button className="btn" onClick={() => navigator.clipboard.writeText(text)}>
        Copy
      </button>
    </div>
  )
}
