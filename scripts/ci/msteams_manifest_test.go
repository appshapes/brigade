package ci_test

import (
	"bytes"
	json "encoding/json/v2"
	"image"
	_ "image/png"
	"os"
	"path/filepath"
	"regexp"
	"slices"
	"testing"

	"github.com/santhosh-tekuri/jsonschema/v6"
)

const msteamsApp = "../../server/msteams"

// TestMSTeamsManifestIsWhatMicrosoftTakes reads the Teams app's manifest, with
// the two ids filled in as its page says, against Microsoft's schema for the
// version it names. The schema is a copy of
// https://developer.microsoft.com/json-schemas/teams/v1.30/MicrosoftTeams.schema.json,
// read on 2026-12-28.
func TestMSTeamsManifestIsWhatMicrosoftTakes(t *testing.T) {
	raw, err := os.ReadFile(filepath.Join(msteamsApp, "manifest.json"))
	if err != nil {
		t.Fatal(err)
	}
	filled := raw
	for placeholder, times := range map[string]int{`"<the app's id>"`: 1, `"<the bot's id>"`: 2} {
		if found := bytes.Count(filled, []byte(placeholder)); found != times {
			t.Fatalf("the manifest names %s %d times and not %d: the page says to fill it in", placeholder, found, times)
		}
		filled = bytes.ReplaceAll(filled, []byte(placeholder), []byte(`"00000000-0000-4000-8000-000000000001"`))
	}
	compiler := jsonschema.NewCompiler()
	compiler.UseRegexpEngine(schemaPattern)
	schema, err := compiler.Compile("testdata/msteams/MicrosoftTeams.schema.v1.30.json")
	if err != nil {
		t.Fatal(err)
	}
	instance, err := jsonschema.UnmarshalJSON(bytes.NewReader(filled))
	if err != nil {
		t.Fatal(err)
	}
	if err := schema.Validate(instance); err != nil {
		t.Fatal(err)
	}

	// What the page and docs/security.md say of the app: it is offered to a
	// person and to a Teams team, and never to a group chat, and asks a team for
	// its channels' messages and settings, and for nothing else.
	var manifest struct {
		Bots []struct {
			Scopes       []string `json:"scopes"`
			TakesUnseen  bool     `json:"supportsTargetedMessages"`
			CommandLists []struct {
				Scopes   []string `json:"scopes"`
				Triggers []string `json:"triggers"`
				Commands []struct {
					Title string `json:"title"`
				} `json:"commands"`
			} `json:"commandLists"`
		} `json:"bots"`
		Icons struct {
			Color   string `json:"color"`
			Outline string `json:"outline"`
		} `json:"icons"`
		Authorization struct {
			Permissions map[string][]struct {
				Name string `json:"name"`
				Type string `json:"type"`
			} `json:"permissions"`
		} `json:"authorization"`
	}
	if err := json.Unmarshal(filled, &manifest); err != nil {
		t.Fatal(err)
	}
	if len(manifest.Bots) != 1 || !slices.Equal(manifest.Bots[0].Scopes, []string{"personal", "team"}) {
		t.Errorf("the app is offered beyond a person's own chat and a Teams team: %+v", manifest.Bots)
	}
	// Teams offers `/sessions` and `/help` in a channel only where the app says
	// that it takes messages nobody else sees.
	inChannels := 0
	for _, bot := range manifest.Bots {
		for _, list := range bot.CommandLists {
			if !slices.Contains(list.Scopes, "team") || !slices.Contains(list.Triggers, "slash") {
				continue
			}
			for _, command := range list.Commands {
				if command.Title != "sessions" && command.Title != "help" {
					t.Errorf("the gateway knows no command %q", command.Title)
				}
				inChannels++
			}
		}
		if !bot.TakesUnseen {
			t.Error("the app does not take a command that its writer alone sees")
		}
	}
	if inChannels != 2 {
		t.Errorf("the app has %d commands in a channel, not `sessions` and `help`", inChannels)
	}
	if manifest.Icons.Color != "color.png" || manifest.Icons.Outline != "outline.png" {
		t.Errorf("the icons are not the two files beside the manifest: %+v", manifest.Icons)
	}
	var asked []string
	for of, permissions := range manifest.Authorization.Permissions {
		for _, permission := range permissions {
			asked = append(asked, of+" "+permission.Type+" "+permission.Name)
		}
	}
	slices.Sort(asked)
	if !slices.Equal(asked, []string{
		"resourceSpecific Application ChannelMessage.Read.Group",
		"resourceSpecific Application ChannelSettings.Read.Group",
	}) {
		t.Errorf("the app asks for other permissions than the two: %v", asked)
	}
}

// unreadPattern is a pattern of the schema that Go's regexp has no form for. It
// takes no text, so a manifest that comes to need it fails the test.
type unreadPattern string

func (unreadPattern) MatchString(string) bool { return false }
func (p unreadPattern) String() string        { return string(p) }

func schemaPattern(pattern string) (jsonschema.Regexp, error) {
	if read, err := regexp.Compile(pattern); err == nil {
		return read, nil
	}
	return unreadPattern(pattern), nil
}

func TestMSTeamsIconsHaveMicrosoftsSizes(t *testing.T) {
	for name, side := range map[string]int{"color.png": 192, "outline.png": 32} {
		f, err := os.Open(filepath.Join(msteamsApp, name))
		if err != nil {
			t.Fatal(err)
		}
		config, _, err := image.DecodeConfig(f)
		_ = f.Close()
		if err != nil {
			t.Fatal(err)
		}
		if config.Width != side || config.Height != side {
			t.Errorf("%s is %dx%d, not %dx%d", name, config.Width, config.Height, side, side)
		}
	}
}
