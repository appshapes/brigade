package foldersync

import (
	"github.com/appshapes/brigade/internal/syncthing"
)

// Missing names the program that file sync through adapter needs and this
// machine's PATH does not have, "" when nothing is missing: `syncthing` for
// the bundled adapter, brigade-sync-<adapter> for any other. A Syncthing
// that another session of this machine started already serves this one too,
// whatever this one's PATH says. It starts nothing and asks nobody, so the
// session-start line and a board command can afford it (work item 741);
// whether the program then works is the watcher's to find out.
func Missing(adapter, stateDir string, environ []string) string {
	name := ExternalPrefix + adapter
	if adapter == BundledAdapter {
		name = "syncthing"
	}
	c := &Client{Environ: environ}
	if _, ok := c.lookPath(name); ok {
		return ""
	}
	return StillMissing(name, stateDir, environ)
}

// StillMissing is missing, what [Missing] answered when the session began,
// or "" once a Syncthing of this machine runs that serves the session too.
func StillMissing(missing, stateDir string, environ []string) string {
	if missing == "syncthing" {
		if _, alive := syncthing.New(stateDir, syncthing.RealDeps(), nil, environ).Daemon(); alive {
			return ""
		}
	}
	return missing
}

// BoardNotShared says why a team's board stays on this machine, and what
// ends that: missing is the program of [Missing], and onServer whether the
// team is on a Brigade server, which then kept no board when the session
// registered: whether it does since is not known. The
// session-start line and every board command say it in these words.
func BoardNotShared(missing string, onServer bool) string {
	if onServer {
		return "the team's server kept no board when this session started, and file sync cannot run here (" + missing + " is not on PATH). " +
			"Whoever runs the server updates it to 0.11.0 or later, and sessions that start after that share the board"
	}
	return "file sync cannot run here (" + missing + " is not on PATH), and the team is on no Brigade server, which would keep the board. " +
		"Install " + missing + ", and sessions that start after that share the board"
}
