// Command brigade-trello-demo puts the made-up board that the Trello sync is
// shown with back as it was (work item 762): "Ferry app" at Trello, with its
// 22 open cards in their lists, order, titles and texts. Whoever shows the
// sync runs it before each showing. The steps around it, with the team that
// has nothing on it, are in docs/developer/build-and-test/trello-demo.md.
//
//	brigade-trello-demo --board <the board's short id> --key-file <file> --token-file <file>
//
// The token is that of the server's own account at Trello, which is on the
// board. So nothing here needs a person's token.
//
// The command makes no card. The server knows a card for its own by its account
// having made it (ADR 0132), so nothing else may make one with that account. It
// only reads, changes what is there and takes comments off, and may run while
// the server does.
//
// The story's cards get its labels and dates too. They are opened again where
// they were archived or marked complete. Three of them have a person, who is
// whoever is on the board beside that account, and nobody else stays on any. No
// name is printed.
//
// A card that the story has not is archived, never deleted. A comment of the
// server's account is taken off, because the story's are people's: the server
// brings none of its own. A person's comment stays: one that the story has not
// is named, and those that it has and the board has not are counted, because
// only a person can write them. A board that is not the story's is left alone.
//
// The command is DEV-ONLY and never shipped; `make build` does not build it.
package main

import (
	"bytes"
	"context"
	_ "embed"
	"encoding/json"
	"flag"
	"fmt"
	"io"
	"net/http"
	"os"
	"slices"
	"strings"
	"time"
)

//go:embed ferry-app.json
var ferryApp []byte

const (
	usage   = "usage: brigade-trello-demo --board <the board's short id> --key-file <file> --token-file <file>\n"
	trello  = "https://api.trello.com/1"
	timeout = 30 * time.Second
	// Trello takes 100 requests in ten seconds of one token.
	between = 150 * time.Millisecond
	// So far apart cards stand in a list at Trello when it places them itself.
	apart = 65536
)

type (
	story struct {
		Lists []string `json:"lists"`
		Cards []card   `json:"cards"`
	}
	// card is one of the story, in the order of its list.
	card struct {
		Number int    `json:"number"`
		Title  string `json:"title"`
		List   string `json:"list"`
		Text   string `json:"text"`
		// KeepsText is for the one whose text looks like a password: it is not written down here.
		KeepsText bool     `json:"keeps_text"`
		Labels    []string `json:"labels"`
		DueInDays int      `json:"due_in_days"`
		Comments  []string `json:"comments"`
		// HasPerson is for those that the board's one person is on.
		HasPerson bool `json:"has_person"`
	}

	named struct {
		ID   string `json:"id"`
		Name string `json:"name"`
	}
	board struct {
		Name  string  `json:"name"`
		Lists []named `json:"lists"`
		// Labels are the board's.
		Labels  []named `json:"labels"`
		Cards   []there `json:"cards"`
		Actions []said  `json:"actions"`
		// Memberships say who is on the board.
		Memberships []struct {
			ID string `json:"idMember"`
		} `json:"memberships"`
	}
	there struct {
		ID          string   `json:"id"`
		Number      int      `json:"idShort"`
		Name        string   `json:"name"`
		Text        string   `json:"desc"`
		List        string   `json:"idList"`
		Labels      []named  `json:"labels"`
		People      []string `json:"idMembers"`
		Due         string   `json:"due"`
		Place       float64  `json:"pos"`
		IsArchived  bool     `json:"closed"`
		IsCompleted bool     `json:"dueComplete"`
	}
	// said is a comment there.
	said struct {
		ID   string `json:"id"`
		By   string `json:"idMemberCreator"`
		Data struct {
			Text string `json:"text"`
			Card struct {
				ID string `json:"id"`
			} `json:"card"`
		} `json:"data"`
	}
)

func main() {
	os.Exit(run(context.Background(), os.Args[1:], trello, between, time.Now(), os.Stdout, os.Stderr))
}

// run is the command with what it talks to handed in.
func run(ctx context.Context, args []string, address string, pause time.Duration, now time.Time, stdout, stderr io.Writer) int {
	flags := flag.NewFlagSet("brigade-trello-demo", flag.ContinueOnError)
	flags.SetOutput(io.Discard)
	id := flags.String("board", "", "")
	keyFile, tokenFile := flags.String("key-file", "", ""), flags.String("token-file", "", "")
	if err := flags.Parse(args); err != nil || *id == "" || strings.ContainsAny(*id, "/?&# ") || *keyFile == "" || *tokenFile == "" || flags.NArg() > 0 {
		_, _ = io.WriteString(stderr, usage)
		return 2
	}
	err := func() error {
		key, err := secret(*keyFile)
		if err != nil {
			return err
		}
		token, err := secret(*tokenFile)
		if err != nil {
			return err
		}
		return (&account{address: address, key: key, token: token, pause: pause, out: stdout}).putsBack(ctx, *id, now)
	}()
	if err != nil {
		_, _ = fmt.Fprintf(stderr, "brigade-trello-demo: %v\n", err)
		return 1
	}
	return 0
}

// account is the server's at Trello.
type account struct {
	address, key, token string
	pause               time.Duration
	out                 io.Writer
}

type fields map[string]any

func (a *account) says(format string, args ...any) { _, _ = fmt.Fprintf(a.out, format+"\n", args...) }

func (a *account) putsBack(ctx context.Context, id string, now time.Time) error {
	var all story
	if err := json.Unmarshal(ferryApp, &all); err != nil {
		return err
	}
	var us named
	if err := a.asks(ctx, http.MethodGet, "/members/me?fields=id", nil, &us); err != nil {
		return err
	}
	var is board
	if err := a.asks(ctx, http.MethodGet, "/boards/"+id+"?fields=name&lists=open&list_fields=name&labels=all&label_fields=name&cards=all&card_fields=idShort,name,desc,idList,labels,idMembers,due,pos,closed,dueComplete&memberships=all&actions=commentCard&actions_limit=1000", nil, &is); err != nil {
		return err
	}
	lists, labels, err := a.isTheStorys(&all, &is)
	if err != nil {
		return err
	}
	person, err := is.person(us.ID)
	if err != nil {
		return err
	}
	changed := 0
	for at, one := range all.Cards {
		card := is.card(one.Number)
		set := one.differs(card, lists, labels, person, now)
		if place := float64((at + 1) * apart); card.Place != place {
			set["pos"] = place
		}
		if len(set) > 0 {
			changed++
			if err := a.asks(ctx, http.MethodPut, "/cards/"+card.ID, set, nil); err != nil {
				return fmt.Errorf("card %d: %w", one.Number, err)
			}
		}
	}
	for _, card := range is.Cards {
		if card.IsArchived || all.card(card.Number) != nil {
			continue
		}
		if err := a.asks(ctx, http.MethodPut, "/cards/"+card.ID, fields{"closed": true}, nil); err != nil {
			return fmt.Errorf("card %d: %w", card.Number, err)
		}
		a.says("archived: %d, which the story has not", card.Number)
	}
	had := map[string]bool{}
	for _, note := range is.Actions {
		number := is.number(note.Data.Card.ID)
		one := all.card(number)
		if one == nil {
			continue
		}
		if note.By != us.ID {
			had[note.Data.Card.ID+note.Data.Text] = true
			if !slices.Contains(one.Comments, note.Data.Text) {
				a.says("left: a person's comment on %d, which the story has not", number)
			}
			continue
		}
		if err := a.asks(ctx, http.MethodDelete, "/actions/"+note.ID, nil, nil); err != nil {
			return fmt.Errorf("a comment on card %d: %w", number, err)
		}
		a.says("taken off: a comment of the server's on %d", number)
	}
	missing := 0
	for _, one := range all.Cards {
		for _, text := range one.Comments {
			if !had[is.card(one.Number).ID+text] {
				missing++
			}
		}
	}
	if missing > 0 {
		a.says("missing: %d of the story's comments, which only a person can write", missing)
	}
	a.says("%s is as the story begins: %d cards, %d of them put back", is.Name, len(all.Cards), changed)
	return nil
}

// isTheStorys says that a board is the one of the story, and gives its lists
// and labels by their names: it has every card, and most by their titles.
func (a *account) isTheStorys(all *story, is *board) (lists, labels map[string]string, err error) {
	same := 0
	for _, one := range all.Cards {
		card := is.card(one.Number)
		if card == nil {
			return nil, nil, fmt.Errorf("%q is not the story's board: it has no card %d", is.Name, one.Number)
		}
		if card.Name == one.Title {
			same++
		}
	}
	if same*4 < len(all.Cards)*3 {
		return nil, nil, fmt.Errorf("%q is not the story's board: %d of its %d cards have the story's titles", is.Name, same, len(all.Cards))
	}
	lists, labels = map[string]string{}, map[string]string{}
	for _, list := range is.Lists {
		lists[list.Name] = list.ID
	}
	for _, label := range is.Labels {
		labels[label.Name] = label.ID
	}
	for _, name := range all.Lists {
		if lists[name] == "" {
			return nil, nil, fmt.Errorf("%q has no open list %q", is.Name, name)
		}
	}
	for _, one := range all.Cards {
		for _, name := range one.Labels {
			if labels[name] == "" {
				return nil, nil, fmt.Errorf("%q has no label %q", is.Name, name)
			}
		}
	}
	return lists, labels, nil
}

// differs is what has to be set for a card to be the story's again.
func (c *card) differs(is *there, lists, labels map[string]string, person string, now time.Time) fields {
	set := fields{}
	if is.Name != c.Title {
		set["name"] = c.Title
	}
	if !c.KeepsText && strings.TrimSpace(is.Text) != c.Text {
		set["desc"] = c.Text
	}
	if is.List != lists[c.List] {
		set["idList"] = lists[c.List]
	}
	if is.IsArchived {
		set["closed"] = false
	}
	if is.IsCompleted {
		set["dueComplete"] = false
	}
	has, wants := []string{}, []string{}
	for _, label := range is.Labels {
		has = append(has, label.ID)
	}
	for _, name := range c.Labels {
		wants = append(wants, labels[name])
	}
	slices.Sort(has)
	slices.Sort(wants)
	if !slices.Equal(has, wants) {
		set["idLabels"] = strings.Join(wants, ",")
	}
	people := []string{}
	if c.HasPerson {
		people = append(people, person)
	}
	if !slices.Equal(is.People, people) {
		set["idMembers"] = strings.Join(people, ",")
	}
	due := ""
	if c.DueInDays > 0 {
		due = now.UTC().Truncate(24*time.Hour).AddDate(0, 0, c.DueInDays).Add(17 * time.Hour).Format("2006-01-02T15:04:05.000Z")
	}
	if is.Due != due {
		set["due"] = due
		if due == "" {
			set["due"] = nil
		}
	}
	return set
}

func (s *story) card(number int) *card {
	for at := range s.Cards {
		if s.Cards[at].Number == number {
			return &s.Cards[at]
		}
	}
	return nil
}

func (b *board) card(number int) *there {
	for at := range b.Cards {
		if b.Cards[at].Number == number {
			return &b.Cards[at]
		}
	}
	return nil
}

// person is the one who is on the board beside the server's account.
func (b *board) person(us string) (string, error) {
	var all []string
	for _, one := range b.Memberships {
		if one.ID != us {
			all = append(all, one.ID)
		}
	}
	if len(all) != 1 {
		return "", fmt.Errorf("%q has %d people on it beside the server's account, and the story has one", b.Name, len(all))
	}
	return all[0], nil
}

func (b *board) number(id string) int {
	for _, card := range b.Cards {
		if card.ID == id {
			return card.Number
		}
	}
	return 0
}

// asks sends one request. The key and the token go in a header, as the server
// sends them, and stand in no message of an error.
func (a *account) asks(ctx context.Context, method, path string, of fields, into any) error {
	time.Sleep(a.pause)
	ctx, cancel := context.WithTimeout(ctx, timeout)
	defer cancel()
	var body io.Reader
	if of != nil {
		text, err := json.Marshal(of)
		if err != nil {
			return err
		}
		body = bytes.NewReader(text)
	}
	request, err := http.NewRequestWithContext(ctx, method, a.address+path, body)
	if err != nil {
		return err
	}
	request.Header.Set("Authorization", fmt.Sprintf("OAuth oauth_consumer_key=%q, oauth_token=%q", a.key, a.token))
	request.Header.Set("Accept", "application/json")
	if of != nil {
		request.Header.Set("Content-Type", "application/json")
	}
	answer, err := http.DefaultClient.Do(request)
	if err != nil {
		return err
	}
	defer func() { _ = answer.Body.Close() }()
	text, err := io.ReadAll(io.LimitReader(answer.Body, 1<<20))
	if err != nil {
		return err
	}
	if answer.StatusCode != http.StatusOK {
		return fmt.Errorf("to %s %s Trello answered %d: %s", method, strings.Split(path, "?")[0], answer.StatusCode, strings.TrimSpace(string(text[:min(len(text), 200)])))
	}
	if into == nil {
		return nil
	}
	return json.Unmarshal(text, into)
}

func secret(path string) (string, error) {
	text, err := os.ReadFile(path)
	if err != nil {
		return "", err
	}
	is := strings.TrimSpace(string(text))
	if is == "" || strings.ContainsAny(is, "\"\r\n ") {
		return "", fmt.Errorf("%s does not hold one key or token", path)
	}
	return is, nil
}
