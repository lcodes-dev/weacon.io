import { useMutation, useQuery } from "@tanstack/react-query"
import { useState } from "react"
import { useLocation } from "react-router"
import { api, type Team, type User } from "../api"

/** The page at `/oauth/authorize`, which an agent outside Weacon opens to be let in to a team. */
export function Allow({ user }: { user: User }) {
  const query = useLocation().search
  const asked = useQuery({
    queryKey: ["authorize", query],
    queryFn: () => api<{ client: string; teams: Team[] }>("GET", `/oauth/authorize${query}`),
    retry: false,
  })
  const [teamId, setTeamId] = useState(() => localStorage.getItem("team"))
  const team = user.teams.find((team) => team.id === teamId) ?? user.teams[0]
  const answer = useMutation({
    mutationFn: (allow: boolean) => api<{ redirect: string }>("POST", `/oauth/authorize${query}`, { team_id: team.id, allow }),
    onSuccess: ({ redirect }) => location.assign(redirect),
  })
  return (
    <div className="flex min-h-dvh items-center justify-center p-4">
      <div className="flex w-[400px] max-w-full flex-col gap-4 rounded-xl border border-line bg-sur p-6">
        {asked.error && <p className="text-acc">{asked.error.message}</p>}
        {asked.data && (
          <>
            <h1 className="text-[17px] font-semibold">
              {asked.data.client} wants to work on tasks in {team.name} for you
            </h1>
            {user.teams.length > 1 && (
              <select aria-label="Team" className="rounded-md border border-fld bg-bg px-2 py-1.5" value={team.id} onChange={(event) => setTeamId(event.target.value)}>
                {user.teams.map((team) => (
                  <option key={team.id} value={team.id}>
                    {team.name}
                  </option>
                ))}
              </select>
            )}
            <p className="text-ink2">
              As {user.name}, in every project of the team, it can read and change tasks, read the docs and propose changes to them, and show its work on
              a task. It can't delete anything, change a page or read anyone's chats. Disconnect it any time in Connect your agent.
            </p>
            {answer.error && <p className="text-acc">{answer.error.message}</p>}
            <div className="flex justify-end gap-2">
              <button className="btn" disabled={answer.isPending} onClick={() => answer.mutate(false)}>
                Deny
              </button>
              <button className="btn btn-primary" disabled={answer.isPending} onClick={() => answer.mutate(true)}>
                Allow
              </button>
            </div>
          </>
        )}
      </div>
    </div>
  )
}
