// What this tab calls a project and a requirement, so that a draft and an act say by the id alone what they are on. The server
// has the bare ids.

export const ofProject = (id: string): string => `project:${id}`;
export const ofRequirement = (project: string, id: string): string => `requirement:${project}:${id}`;

/** What such an id is of; nothing for a work item's. */
export function onProject(id: string): { project: string; requirement?: string } | undefined {
  const [kind, project, requirement] = id.split(":");
  if (kind === "project" && project) return { project };
  return kind === "requirement" && project && requirement ? { project, requirement } : undefined;
}

export const bareId = (id: string): string => id.slice(id.lastIndexOf(":") + 1);

/** A name as it is said: of an address, what is before the @. */
export const short = (name: string): string => name.replace(/(.)@.*/, "$1");
