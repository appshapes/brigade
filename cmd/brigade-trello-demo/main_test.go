package main

import (
	"encoding/json"
	"fmt"
	"io"
	"net/http"
	"net/http/httptest"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"testing"
	"time"
)

var now = time.Date(2027, 1, 4, 9, 30, 0, 0, time.UTC)

// at is a Trello with one board, which keeps what it is told.
type at struct {
	t      *testing.T
	board  board
	asked  []string
	refuse string
}

// begins is the board as the story has it, but for its places and dates.
func begins(t *testing.T) *at {
	t.Helper()
	var all story
	if err := json.Unmarshal(ferryApp, &all); err != nil {
		t.Fatal(err)
	}
	is := board{Name: "Ferry app"}
	if err := json.Unmarshal([]byte(`[{"idMember": "us"}, {"idMember": "kim"}]`), &is.Memberships); err != nil {
		t.Fatal(err)
	}
	for _, name := range all.Lists {
		is.Lists = append(is.Lists, named{ID: "list-" + name, Name: name})
	}
	for _, name := range []string{"App", "Customer asked", "Website", "Bug", "Mail", "Payments"} {
		is.Labels = append(is.Labels, named{ID: "label-" + name, Name: name})
	}
	for nth, one := range all.Cards {
		card := there{ID: fmt.Sprintf("card-%d", one.Number), Number: one.Number, Name: one.Title, Text: one.Text, List: "list-" + one.List, Place: float64(nth + 1)}
		if one.KeepsText {
			card.Text = "What looks like a password"
		}
		for _, name := range one.Labels {
			card.Labels = append(card.Labels, named{ID: "label-" + name, Name: name})
		}
		is.Cards = append(is.Cards, card)
		for _, text := range one.Comments {
			is.Actions = append(is.Actions, comment(card.ID, "kim", text))
		}
	}
	is.Cards = append(is.Cards, there{ID: "card-5", Number: 5, Name: "An archived card 5", List: "list-Done", IsArchived: true})
	return &at{t: t, board: is}
}

func comment(card, by, text string) said {
	one := said{ID: "note-" + text, By: by}
	one.Data.Text, one.Data.Card.ID = text, card
	return one
}

func (a *at) ServeHTTP(w http.ResponseWriter, r *http.Request) {
	what := r.Method + " " + r.URL.Path
	a.asked = append(a.asked, what)
	if a.refuse != "" && strings.HasPrefix(what, a.refuse) {
		w.WriteHeader(http.StatusUnauthorized)
		_, _ = io.WriteString(w, "invalid token")
		return
	}
	switch {
	case what == "GET /members/me":
		_ = json.NewEncoder(w).Encode(named{ID: "us"})
	case what == "GET /boards/b1":
		_ = json.NewEncoder(w).Encode(a.board)
	case r.Method == http.MethodPut:
		nth := slices.IndexFunc(a.board.Cards, func(card there) bool { return "/cards/"+card.ID == r.URL.Path })
		card := &a.board.Cards[nth]
		var set struct {
			Labels *string `json:"idLabels"`
			People *string `json:"idMembers"`
		}
		text, _ := io.ReadAll(r.Body)
		if err := json.Unmarshal(text, &set); err != nil {
			a.t.Errorf("%s: %s", what, text)
		}
		if set.People != nil {
			card.People = strings.FieldsFunc(*set.People, func(c rune) bool { return c == ',' })
			if len(card.People) == 0 {
				card.People = nil
			}
			text = []byte(strings.Replace(string(text), `"idMembers":`, `"set":`, 1))
		}
		if json.Unmarshal(text, card) != nil {
			a.t.Errorf("%s: %s", what, text)
		}
		if strings.Contains(string(text), `"due":null`) {
			card.Due = ""
		}
		if set.Labels != nil {
			card.Labels = nil
			for _, id := range strings.FieldsFunc(*set.Labels, func(c rune) bool { return c == ',' }) {
				card.Labels = append(card.Labels, named{ID: id})
			}
		}
	case r.Method == http.MethodDelete:
		a.board.Actions = slices.DeleteFunc(a.board.Actions, func(note said) bool { return "/actions/"+note.ID == r.URL.Path })
	default:
		a.t.Errorf("asked for %s", what)
	}
	if r.Method != http.MethodGet {
		_, _ = io.WriteString(w, "{}")
	}
}

func (a *at) card(number int) *there { return a.board.card(number) }

func write(t *testing.T, name, text string) string {
	t.Helper()
	path := filepath.Join(t.TempDir(), name)
	if err := os.WriteFile(path, []byte(text), 0o600); err != nil {
		t.Fatal(err)
	}
	return path
}

func (a *at) runs() (code int, stdout, stderr string) {
	a.t.Helper()
	server := httptest.NewServer(a)
	defer server.Close()
	a.asked = nil
	var out, err strings.Builder
	args := []string{"--board", "b1", "--key-file", write(a.t, "key", "the-key\n"), "--token-file", write(a.t, "token", "the-token")}
	code = run(a.t.Context(), args, server.URL, 0, now, &out, &err)
	return code, out.String(), err.String()
}

func TestWhatAShowingDidIsPutBack(t *testing.T) {
	a := begins(t)
	if code, out, said := a.runs(); code != 0 {
		t.Fatalf("exit %d, %q, %q", code, out, said)
	}
	// As the story begins, nothing is asked but how it is.
	code, out, said := a.runs()
	if code != 0 || out != "Ferry app is as the story begins: 22 cards, 0 of them put back\n" || len(a.asked) != 2 {
		t.Fatalf("exit %d, %q, %q, asked %v", code, out, said, a.asked)
	}
	on := []int{}
	for _, card := range a.board.Cards {
		if slices.Equal(card.People, []string{"kim"}) {
			on = append(on, card.Number)
		} else if len(card.People) > 0 {
			t.Errorf("%v on %d", card.People, card.Number)
		}
	}
	if !slices.Equal(on, []int{38, 41, 45}) {
		t.Errorf("the person is on %v", on)
	}
	want, _ := json.Marshal(a.board)

	moved, settled, ended := a.card(41), a.card(38), a.card(45)
	moved.List, moved.Place = "list-Done", 3
	settled.Text, settled.Name, settled.Labels, settled.Due = "Both texts", "Another", nil, "2027-02-01T17:00:00.000Z"
	ended.IsArchived, ended.IsCompleted = true, true
	a.card(12).Due = "2027-02-01T17:00:00.000Z"
	a.card(41).People, a.card(44).People = []string{"us", "kim"}, []string{"kim"}
	a.board.Actions = append(a.board.Actions, comment("card-38", "us", "dana: I have begun."))
	secret := a.card(48).Text
	a.board.Cards = append(a.board.Cards, there{ID: "card-68", Number: 68, Name: "Say on the ticket when the money comes", List: "list-Ideas"})
	code, out, said = a.runs()
	if code != 0 || !strings.Contains(out, "archived: 68,") || !strings.Contains(out, "taken off: a comment of the server's on 38\n") || !strings.HasSuffix(out, "22 cards, 5 of them put back\n") {
		t.Fatalf("exit %d, %q, %q", code, out, said)
	}
	if !a.card(68).IsArchived || a.card(48).Text != secret {
		t.Errorf("%+v, %+v", a.card(68), a.card(48))
	}
	a.board.Cards = a.board.Cards[:len(a.board.Cards)-1]
	for nth := range a.board.Cards {
		for label := range a.board.Cards[nth].Labels {
			one := &a.board.Cards[nth].Labels[label]
			one.Name = strings.TrimPrefix(one.ID, "label-")
		}
	}
	if is, _ := json.Marshal(a.board); string(is) != string(want) {
		t.Errorf("it is\n%s\nand was\n%s", is, want)
	}

	// Nobody's words are taken off but the server's own.
	a.board.Actions = append(a.board.Actions, comment("card-41", "kim", "Can it wait?"))
	if _, out, _ := a.runs(); !strings.Contains(out, "left: a person's comment on 41,") || len(a.asked) != 2 {
		t.Errorf("%q, asked %v", out, a.asked)
	}

	// One that the server wrote is not the story's, whatever it says.
	for nth := range a.board.Actions {
		if a.card(41).ID == a.board.Actions[nth].Data.Card.ID {
			a.board.Actions[nth].By = "us"
		}
	}
	if _, out, _ := a.runs(); !strings.Contains(out, "missing: 3 of the story's comments,") || strings.Contains(out, "kim") {
		t.Errorf("%q", out)
	}
}

func TestAnotherBoardIsLeftAlone(t *testing.T) {
	for want, make := range map[string]func(*at){
		"it has no card 12": func(a *at) { a.card(12).Number = 112 },
		"16 of its 22 cards have the story's titles": func(a *at) {
			for nth := range 6 {
				a.board.Cards[nth].Name = "Somebody's own"
			}
		},
		`has no open list "Done"`:                        func(a *at) { a.board.Lists = a.board.Lists[:4] },
		"has 2 people on it beside the server's account": func(a *at) { a.board.Memberships = append(a.board.Memberships, a.board.Memberships[1]) },
		"has 0 people on it beside the server's account": func(a *at) { a.board.Memberships = a.board.Memberships[:1] },
		`has no label "Bug"`:                             func(a *at) { a.board.Labels[3].Name = "Fault" },
	} {
		a := begins(t)
		make(a)
		code, out, said := a.runs()
		if code != 1 || out != "" || !strings.Contains(said, want) || len(a.asked) != 2 {
			t.Errorf("%s: exit %d, %q, %q, asked %v", want, code, out, said, a.asked)
		}
	}
}

func TestARefusalNamesNoSecret(t *testing.T) {
	for _, refuse := range []string{"GET /members/me", "GET /boards/b1", "PUT /cards/"} {
		a := begins(t)
		a.refuse = refuse
		code, out, said := a.runs()
		if code != 1 || out != "" || !strings.Contains(said, "Trello answered 401") {
			t.Errorf("%s: exit %d, %q, %q", refuse, code, out, said)
		}
		if strings.Contains(said, "the-key") || strings.Contains(said, "the-token") {
			t.Errorf("%s: %q has a secret in it", refuse, said)
		}
	}
}

func TestWhatItIsNotCalledWith(t *testing.T) {
	key := write(t, "key", "the-key")
	calls := func(args ...string) (int, string) {
		var out, said strings.Builder
		return run(t.Context(), args, "http://127.0.0.1:1", 0, now, &out, &said), said.String()
	}
	for _, args := range [][]string{nil, {"--board", "b1"}, {"--board", "b1", "--key-file", key}, {"--board", "b1/cards", "--key-file", key, "--token-file", key}, {"--board", "b1", "--key-file", key, "--token-file", key, "more"}} {
		if code, said := calls(args...); code != 2 || said != usage {
			t.Errorf("%v: exit %d, %q", args, code, said)
		}
	}
	two := write(t, "two", "a\nb")
	if code, said := calls("--board", "b1", "--key-file", key, "--token-file", two); code != 1 || !strings.Contains(said, "does not hold one key or token") {
		t.Errorf("a file with two lines: exit %d, %q", code, said)
	}
}
