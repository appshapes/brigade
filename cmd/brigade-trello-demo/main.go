// Command brigade-trello-demo makes the made-up board that the Trello sync is
// shown with (work item 762): "Ferry app", a company's board of 60 cards, new
// at Trello each time it runs. The steps around it, with the team that has
// nothing on it, are in docs/developer/build-and-test/trello-demo.md.
//
//	brigade-trello-demo --key-file <file> --token-file <file> [--token-file <file>]… [--name <name>]
//
// The first token is that of whoever owns the board; each further one is
// another person's, who is put on the board and writes their own comments
// there. The people of the made-up company are given to them in that order.
// What belongs to somebody without a token is left out: nobody writes in
// another's name.
//
// It only ever makes a board. It changes and deletes none that is there.
//
// The command is DEV-ONLY and never shipped; `make build` does not build it.
package main

import (
	"bytes"
	"context"
	_ "embed"
	"encoding/json"
	"errors"
	"flag"
	"fmt"
	"io"
	"net/http"
	"os"
	"strings"
	"time"
)

//go:embed ferry-app.json
var ferryApp []byte

const (
	usage   = "usage: brigade-trello-demo --key-file <file> --token-file <file> [--token-file <file>]… [--name <name>]\n"
	trello  = "https://api.trello.com/1"
	timeout = 30 * time.Second
	// Trello takes 100 requests in ten seconds of one token.
	between = 150 * time.Millisecond
)

type (
	content struct {
		Lists  []string `json:"lists"`
		Labels []struct {
			Name   string `json:"name"`
			Colour string `json:"colour"`
		} `json:"labels"`
		People []string `json:"people"`
		Cards  []card   `json:"cards"`
	}
	card struct {
		Title      string      `json:"title"`
		List       string      `json:"list"`
		Text       string      `json:"text"`
		Labels     []string    `json:"labels"`
		People     []string    `json:"people"`
		DueInDays  int         `json:"due_in_days"`
		Checklists []checklist `json:"checklists"`
		Comments   []struct {
			By   string `json:"by"`
			Text string `json:"text"`
		} `json:"comments"`
		Archived bool `json:"archived"`
	}
	checklist struct {
		Name  string `json:"name"`
		Ticks []struct {
			Text string `json:"text"`
			Done bool   `json:"done"`
		} `json:"ticks"`
	}
)

type tokenFiles []string

func (t *tokenFiles) String() string { return strings.Join(*t, ", ") }

func (t *tokenFiles) Set(path string) error {
	*t = append(*t, path)
	return nil
}

func main() {
	os.Exit(run(context.Background(), os.Args[1:], trello, between, os.Stdout, os.Stderr))
}

// run is the command with what it talks to handed in.
func run(ctx context.Context, args []string, address string, pause time.Duration, stdout, stderr io.Writer) int {
	flags := flag.NewFlagSet("brigade-trello-demo", flag.ContinueOnError)
	flags.SetOutput(io.Discard)
	keyFile := flags.String("key-file", "", "")
	name := flags.String("name", "Ferry app", "")
	var tokens tokenFiles
	flags.Var(&tokens, "token-file", "")
	if err := flags.Parse(args); err != nil || *keyFile == "" || len(tokens) == 0 || flags.NArg() > 0 {
		_, _ = io.WriteString(stderr, usage)
		return 2
	}
	link, err := demo(ctx, address, pause, *keyFile, tokens, *name)
	if err != nil {
		_, _ = fmt.Fprintf(stderr, "brigade-trello-demo: %v\n", err)
		return 1
	}
	_, _ = fmt.Fprintf(stdout, "made: %s\n", link)
	return 0
}

// person is somebody at Trello whose token this has.
type person struct {
	address, key, token string
	pause               time.Duration
	id                  string
}

func demo(ctx context.Context, address string, pause time.Duration, keyFile string, tokenFiles []string, name string) (string, error) {
	var all content
	if err := json.Unmarshal(ferryApp, &all); err != nil {
		return "", err
	}
	if len(tokenFiles) > len(all.People) {
		return "", fmt.Errorf("the company has %d people, and there are %d tokens", len(all.People), len(tokenFiles))
	}
	key, err := secret(keyFile)
	if err != nil {
		return "", err
	}
	// By the name of each in the made-up company, whoever plays them.
	plays := map[string]*person{}
	for at, file := range tokenFiles {
		token, err := secret(file)
		if err != nil {
			return "", err
		}
		who := &person{address: address, key: key, token: token, pause: pause}
		if who.id, err = who.makes(ctx, http.MethodGet, "/members/me", nil); err != nil {
			return "", err
		}
		plays[all.People[at]] = who
	}
	owner := plays[all.People[0]]
	var board struct {
		ID  string `json:"id"`
		URL string `json:"shortUrl"`
	}
	if err := owner.asks(ctx, http.MethodPost, "/boards", fields{"name": name, "defaultLists": false, "defaultLabels": false, "prefs_permissionLevel": "private"}, &board); err != nil {
		return "", err
	}
	if err := fills(ctx, all, plays, owner, board.ID); err != nil {
		return "", fmt.Errorf("%s was begun and is not whole: %w", board.URL, err)
	}
	return board.URL, nil
}

func fills(ctx context.Context, all content, plays map[string]*person, owner *person, board string) error {
	for _, name := range all.People[1:] {
		who, is := plays[name]
		if !is {
			continue
		}
		if err := owner.asks(ctx, http.MethodPut, "/boards/"+board+"/members/"+who.id, fields{"type": "normal"}, nil); err != nil {
			return err
		}
	}
	lists, labels := map[string]string{}, map[string]string{}
	for at, name := range all.Lists {
		id, err := owner.makes(ctx, http.MethodPost, "/lists", fields{"name": name, "idBoard": board, "pos": (at + 1) * 1024})
		if err != nil {
			return err
		}
		lists[name] = id
	}
	for _, label := range all.Labels {
		id, err := owner.makes(ctx, http.MethodPost, "/labels", fields{"name": label.Name, "color": label.Colour, "idBoard": board})
		if err != nil {
			return err
		}
		labels[label.Name] = id
	}
	// One after the other: each takes the next number there, and people call them by it.
	for _, one := range all.Cards {
		if err := adds(ctx, one, plays, owner, lists, labels); err != nil {
			return fmt.Errorf("%q: %w", one.Title, err)
		}
	}
	return nil
}

func adds(ctx context.Context, one card, plays map[string]*person, owner *person, lists, labels map[string]string) error {
	of := fields{"name": one.Title, "idList": lists[one.List], "desc": one.Text, "pos": "bottom"}
	var on, with []string
	for _, name := range one.People {
		if who, is := plays[name]; is {
			on = append(on, who.id)
		}
	}
	for _, name := range one.Labels {
		with = append(with, labels[name])
	}
	of["idMembers"], of["idLabels"] = strings.Join(on, ","), strings.Join(with, ",")
	if one.DueInDays > 0 {
		of["due"] = time.Now().UTC().AddDate(0, 0, one.DueInDays).Truncate(time.Hour).Format(time.RFC3339)
	}
	id, err := owner.makes(ctx, http.MethodPost, "/cards", of)
	if err != nil {
		return err
	}
	for _, list := range one.Checklists {
		made, err := owner.makes(ctx, http.MethodPost, "/checklists", fields{"idCard": id, "name": list.Name})
		if err != nil {
			return err
		}
		for _, tick := range list.Ticks {
			if err := owner.asks(ctx, http.MethodPost, "/checklists/"+made+"/checkItems", fields{"name": tick.Text, "checked": tick.Done}, nil); err != nil {
				return err
			}
		}
	}
	for _, comment := range one.Comments {
		who, is := plays[comment.By]
		if !is {
			continue
		}
		if err := who.asks(ctx, http.MethodPost, "/cards/"+id+"/actions/comments", fields{"text": comment.Text}, nil); err != nil {
			return err
		}
	}
	if one.Archived {
		return owner.asks(ctx, http.MethodPut, "/cards/"+id, fields{"closed": true, "dueComplete": true}, nil)
	}
	return nil
}

type fields map[string]any

// makes asks for something that has an id, and gives that.
func (p *person) makes(ctx context.Context, method, path string, of fields) (string, error) {
	var made struct {
		ID string `json:"id"`
	}
	if err := p.asks(ctx, method, path, of, &made); err != nil {
		return "", err
	}
	if made.ID == "" {
		return "", errors.New("no id in the answer of Trello to " + method + " " + path)
	}
	return made.ID, nil
}

// asks sends one request. The key and the token go in a header, as the server
// sends them, and stand in no message of an error.
func (p *person) asks(ctx context.Context, method, path string, of fields, into any) error {
	time.Sleep(p.pause)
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
	request, err := http.NewRequestWithContext(ctx, method, p.address+path, body)
	if err != nil {
		return err
	}
	request.Header.Set("Authorization", fmt.Sprintf("OAuth oauth_consumer_key=%q, oauth_token=%q", p.key, p.token))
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
		return fmt.Errorf("to %s %s Trello answered %d: %s", method, path, answer.StatusCode, strings.TrimSpace(string(text[:min(len(text), 200)])))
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
