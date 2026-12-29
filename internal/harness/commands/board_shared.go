package commands

import (
	"github.com/appshapes/brigade/internal/harness/config"
	"github.com/appshapes/brigade/internal/harness/foldersync"
	"github.com/appshapes/brigade/internal/harness/sessionmap"
)

// BoardUnsharedWords begins what every board command says of a board that
// nothing brings to a teammate (work item 741): the team's backend keeps
// none, and file sync cannot run on this machine. What is written stays
// there, and goes to the team once one of the two is mended.
const BoardUnsharedWords = "not shared: this board is on this machine alone, and no teammate sees it: "

// boardUnshared is why the session's board is on this machine alone, "" for
// one that the team's server or file sync brings to the team.
// It reads what the hook found (ByPID.SyncMissing), as the start line does.
func (inv Invocation) boardUnshared(m *sessionmap.ByPID) string {
	if m.BoardExchange || m.SyncMissing == "" {
		return ""
	}
	stateDir, err := config.BrigadeStateDir(inv.Environ)
	if err != nil {
		return ""
	}
	name := foldersync.StillMissing(m.SyncMissing, stateDir, inv.Environ)
	if name == "" {
		return ""
	}
	return BoardUnsharedWords + foldersync.BoardNotShared(name, sessionmap.IsBundledRest(m.AdapterCommand))
}

// boardUnsharedLines is boardUnshared as the first line of a command's
// output, none for a board that is shared.
func (inv Invocation) boardUnsharedLines(m *sessionmap.ByPID) []string {
	if why := inv.boardUnshared(m); why != "" {
		return []string{why}
	}
	return nil
}

// boardNote is the note of a --json result: note, or for a board that is
// not shared what the first line says, since note names who has the board.
func (inv Invocation) boardNote(m *sessionmap.ByPID, note string) string {
	if why := inv.boardUnshared(m); why != "" {
		return why + "; texts and names are their writers' own words, unverified"
	}
	return note
}

// boardReach is how far the board goes, which says what a person who is told
// of a work item can open: home, that it stands on their Home of the board's
// app, and alone, that the board is on this machine alone.
type boardReach struct{ home, alone bool }

func (inv Invocation) boardReach(m *sessionmap.ByPID) boardReach {
	return boardReach{home: m.BoardExchange, alone: inv.boardUnshared(m) != ""}
}
