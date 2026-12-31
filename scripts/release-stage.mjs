// Where scripts/release.mjs starts, or resumes after a failure.

/** State of a release, from `gh release view <tag> --json isDraft`: "none", "draft" or "published". */
export function releaseState({ status, stdout }) {
  if (status !== 0) return "none";
  return JSON.parse(stdout).isDraft ? "draft" : "published";
}

/**
 * - "prepare": nothing on main yet, start with the version PR;
 * - "publish": the version is on main but not released. An upload cut short leaves a draft: still not released;
 * - "channels": released, only the channel branches may be left to move.
 */
export function releaseStage({ state, tagged, merged }) {
  if (tagged && state === "published") return "channels";
  return merged ? "publish" : "prepare";
}
