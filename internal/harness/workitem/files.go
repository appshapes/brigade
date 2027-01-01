package workitem

import (
	"slices"
	"strconv"
	"strings"
	"time"

	"github.com/appshapes/brigade/internal/protocol"
)

// files.go is what the board holds of a file on a work item (work item 781):
// its name, its size and what tells its bytes from any others. The bytes are
// on the team's Brigade server alone, which gives out what they are and never
// what a change says of them: like all of the folder, this is anyone's text.
//
// A file's bytes never change, so what the first change that adds it says of it
// holds, and a second one that adds the same says nothing.

// What a change can carry of files, at most, and how many a work item is read
// to have or to have had.
const (
	MaxFilesInChange = 20
	MaxFileChars     = 200
	MaxFileSize      = 1 << 40
	maxFileKind      = 64
	maxFilesRead     = 1000
)

// What a line of the history says of the files of one change: the first few by
// name, and not all of a long name. Written small, a change can do something to
// many.
const (
	maxFilesNamed    = 5
	maxFileNameNamed = 60
)

// filesFit is changeFits for a description, or a comment, with files beside it,
// each with 600 bytes for its ids and its facts. The two together with files do
// not fit at 12 bytes a code point, and do at the four that a writer spends.
const (
	filesFit = 12*(MaxDescriptionChars+MaxFilesInChange*MaxFileChars) + 600*MaxFilesInChange + 16<<10

	_ = uint(MaxChangeBytes - filesFit)
)

// noFileName is the name of a file whose own cannot be used.
const noFileName = "file"

// FileFields is what a change says of one file: all of it, when it adds the
// file, or with Gone that it takes the file away (true) or puts it back
// (false).
type FileFields struct {
	ID   string `json:"id"`
	Name string `json:"name,omitzero"`
	Size int    `json:"size,omitzero"`
	// Kind is a media type, "image/png", as the server read it from the bytes.
	Kind string `json:"kind,omitzero"`
	// Print is the bytes' SHA-256: "sha256:" and 64 hexadecimal digits.
	Print string `json:"print,omitzero"`
	// Wide and High are a picture's sides, and Small says that the server has a
	// small version of it too.
	Wide  int  `json:"wide,omitzero"`
	High  int  `json:"high,omitzero"`
	Small bool `json:"small,omitzero"`
	// There is its id in the tool that it came from: a text from there names
	// it by that.
	There string `json:"there,omitzero"`
	Gone  *bool  `json:"gone,omitzero"`
	// ForGood stands beside a Gone that is true: the file is gone in the tool
	// that it came from, or only some may read it there, so nothing here puts
	// it back (ADR 0155). Whoever knows nothing of it reads Gone alone.
	ForGood bool `json:"for_good,omitzero"`
	// Went is the id that the tool gave it when it was put on the card there,
	// and empty once it is there no more. The server says it, of a file that
	// the item has.
	Went *string `json:"went,omitzero"`
}

// A File is a file of a work item, and who added it when.
type File struct {
	ID    string `json:"id"`
	Name  string `json:"name"`
	Size  int    `json:"size"`
	Kind  string `json:"kind,omitzero"`
	Print string `json:"print"`
	Wide  int    `json:"wide,omitzero"`
	High  int    `json:"high,omitzero"`
	Small bool   `json:"small,omitzero"`
	There string `json:"there,omitzero"`
	// Went is its id on the card in another tool that it was added to from
	// here.
	Went    string    `json:"went,omitzero"`
	At      time.Time `json:"at"`
	By      string    `json:"by,omitzero"`
	ByID    string    `json:"by_id,omitzero"`
	Session string    `json:"session,omitzero"`
	// Theirs is there for one that was added in another tool.
	Theirs *Theirs `json:"theirs,omitzero"`
	// GoneAt is when it was taken away, for one that is.
	GoneAt time.Time `json:"gone_at,omitzero"`
	// ForGood says of one that is gone that nothing puts it back. Its name is
	// told no more.
	ForGood bool `json:"for_good,omitzero"`
}

// fileName is the name a file goes by: on one line, and nothing of a path.
func fileName(name string) string {
	name = Line(name)
	name = strings.TrimSpace(name[strings.LastIndexAny(name, `/\`)+1:])
	if name == "" || name == "." || name == ".." {
		return noFileName
	}
	return protocol.TruncateRunes(name, MaxFileChars)
}

// validFileKind reports whether kind can be a media type without parameters.
func validFileKind(kind string) bool {
	of, one, ok := strings.Cut(kind, "/")
	return ok && of != "" && one != "" && len(kind) <= maxFileKind && !strings.ContainsFunc(of+one, func(c rune) bool {
		return (c < '0' || c > '9') && (c < 'a' || c > 'z') && !strings.ContainsRune("-+.", c)
	})
}

// validPrint reports whether it can be a file's.
func validPrint(of string) bool {
	digits, ok := strings.CutPrefix(of, "sha256:")
	return ok && len(digits) == 64 && !strings.ContainsFunc(digits, func(c rune) bool {
		return (c < '0' || c > '9') && (c < 'a' || c > 'f')
	})
}

// cleanFiles is what can be used of a change's files, each once.
func cleanFiles(all []FileFields) []FileFields {
	var out []FileFields
	for _, f := range all {
		if !ValidID(f.ID) || f.Gone == nil && f.Went == nil && !validPrint(f.Print) || len(out) >= MaxFilesInChange ||
			slices.ContainsFunc(out, func(had FileFields) bool { return had.ID == f.ID }) {
			continue
		}
		if f.Gone != nil || f.Went != nil {
			if f.Went != nil && *f.Went != "" && !validElsewhereID(*f.Went) {
				f.Went = nil
			}
			out = append(out, FileFields{ID: f.ID, Gone: f.Gone, ForGood: f.ForGood && f.Gone != nil && *f.Gone, Went: f.Went})
			continue
		}
		f.Name, f.There, f.ForGood = fileName(f.Name), elsewhereID(f.There), false
		f.Size = min(max(f.Size, 0), MaxFileSize)
		if !validFileKind(f.Kind) {
			f.Kind = ""
		}
		if f.Wide, f.High = elsewhereCount(f.Wide), elsewhereCount(f.High); f.Wide == 0 || f.High == 0 {
			f.Wide, f.High = 0, 0
		}
		out = append(out, f)
	}
	return out
}

// goneForGood is the files of an item that are gone for good after all of its
// changes. Only Jira can say so, and of its own files alone: one from another
// tool can be put back, whatever somebody wrote by hand.
func goneForGood(changes []*Change) map[string]bool {
	if !slices.ContainsFunc(changes, func(c *Change) bool {
		return isOfJira(c.Theirs) && slices.ContainsFunc(c.Files, func(f FileFields) bool { return f.ForGood })
	}) {
		return nil
	}
	isTheirs, out := map[string]bool{}, map[string]bool{}
	for _, c := range changes {
		for _, f := range c.Files {
			if _, had := isTheirs[f.ID]; !had && f.Gone == nil && f.Went == nil {
				isTheirs[f.ID] = isOfJira(c.Theirs)
			}
			if f.ForGood && isOfJira(c.Theirs) && isTheirs[f.ID] {
				out[f.ID] = true
			}
		}
	}
	return out
}

func isOfJira(theirs *Theirs) bool { return theirs != nil && theirs.Tool == "jira" }

// keepFiles does to the item's files what the change says, and says what that
// changed, and of which files. Those of lost are gone for good in the end, so
// no line names them, also none from before that.
func (it *Item) keepFiles(c *Change, by, byID string, lost map[string]bool) (what, of []string) {
	nowLost := 0
	for _, f := range c.Files {
		i := slices.IndexFunc(it.files, func(had File) bool { return had.ID == f.ID })
		if f.Went != nil && i >= 0 && c.Theirs != nil {
			it.files[i].Went = *f.Went
		}
		if i >= 0 && it.files[i].ForGood {
			continue
		}
		if f.ForGood && i >= 0 && isOfJira(c.Theirs) && isOfJira(it.files[i].Theirs) {
			it.files[i].ForGood = true
			if it.files[i].GoneAt.IsZero() {
				it.files[i].GoneAt = c.At
			}
			nowLost++
			of = append(of, f.ID)
			continue
		}
		done := "added "
		switch {
		case f.Gone == nil && f.Went == nil && i < 0 && len(it.files) < maxFilesRead:
			i = len(it.files)
			it.files = append(it.files, File{ID: f.ID, Name: f.Name, Size: f.Size, Kind: f.Kind, Print: f.Print, Wide: f.Wide, High: f.High, Small: f.Small,
				There: f.There, At: c.At, By: by, ByID: byID, Session: c.Session, Theirs: c.Theirs})
		case f.Gone == nil || i < 0 || *f.Gone == !it.files[i].GoneAt.IsZero():
			continue
		case *f.Gone:
			done, it.files[i].GoneAt = "removed ", c.At
		default:
			done, it.files[i].GoneAt = "put back ", time.Time{}
		}
		// What follows after "; " in a line of the history is another thing
		// that was done.
		if len(what) < maxFilesNamed {
			name := "a file"
			if !lost[f.ID] {
				name = strings.ReplaceAll(protocol.TruncateRunes(it.files[i].Name, maxFileNameNamed), ";", ",")
			}
			what = append(what, done+name)
		}
		of = append(of, f.ID)
	}
	if more := len(of) - nowLost - len(what); more == 1 {
		what = append(what, "and 1 more file")
	} else if more > 1 {
		what = append(what, "and "+strconv.Itoa(more)+" more files")
	}
	if nowLost == 1 {
		what = append(what, "deleted a file, or let only some read it")
	} else if nowLost > 1 {
		what = append(what, "deleted "+strconv.Itoa(nowLost)+" files, or let only some read them")
	}
	return what, of
}

// tellFiles sets which files the item has, and which it had: the one that was
// taken away last is the first of those.
func (it *Item) tellFiles() {
	for _, f := range it.files {
		if f.GoneAt.IsZero() {
			it.Files = append(it.Files, f)
		} else {
			if f.ForGood {
				f.Name = noFileName
			}
			it.FilesGone = append(it.FilesGone, f)
		}
	}
	slices.SortStableFunc(it.FilesGone, func(x, y File) int { return y.GoneAt.Compare(x.GoneAt) })
}
