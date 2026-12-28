package ci_test

import (
	"bytes"
	json "encoding/json/v2"
	"image"
	_ "image/png"
	"os"
	"path/filepath"
	"regexp"
	"testing"

	"github.com/santhosh-tekuri/jsonschema/v6"
)

const msteamsApp = "../../server/msteams"

// TestMSTeamsManifestIsWhatMicrosoftTakes reads the Teams app's manifest, with
// the two ids filled in as its page says, against Microsoft's schema for the
// version it names. The schema is a copy of
// https://developer.microsoft.com/json-schemas/teams/v1.25/MicrosoftTeams.schema.json,
// read on 2026-12-27.
func TestMSTeamsManifestIsWhatMicrosoftTakes(t *testing.T) {
	raw, err := os.ReadFile(filepath.Join(msteamsApp, "manifest.json"))
	if err != nil {
		t.Fatal(err)
	}
	filled := raw
	for _, placeholder := range []string{`"<the app's id>"`, `"<the bot's id>"`} {
		if bytes.Count(filled, []byte(placeholder)) != 1 {
			t.Fatalf("the manifest has to name %s once: the page says to fill it in", placeholder)
		}
		filled = bytes.Replace(filled, []byte(placeholder), []byte(`"00000000-0000-4000-8000-000000000001"`), 1)
	}
	compiler := jsonschema.NewCompiler()
	compiler.UseRegexpEngine(schemaPattern)
	schema, err := compiler.Compile("testdata/msteams/MicrosoftTeams.schema.v1.25.json")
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
	// person alone, and asks for nothing.
	var manifest struct {
		Bots []struct {
			Scopes []string `json:"scopes"`
		} `json:"bots"`
		Icons struct {
			Color   string `json:"color"`
			Outline string `json:"outline"`
		} `json:"icons"`
		Authorization   any `json:"authorization"`
		ChannelFeatures any `json:"supportsChannelFeatures"`
	}
	if err := json.Unmarshal(filled, &manifest); err != nil {
		t.Fatal(err)
	}
	if len(manifest.Bots) != 1 || len(manifest.Bots[0].Scopes) != 1 || manifest.Bots[0].Scopes[0] != "personal" {
		t.Errorf("the app is offered beyond a person's own chat: %+v", manifest.Bots)
	}
	if manifest.Icons.Color != "color.png" || manifest.Icons.Outline != "outline.png" {
		t.Errorf("the icons are not the two files beside the manifest: %+v", manifest.Icons)
	}
	if manifest.Authorization != nil || manifest.ChannelFeatures != nil {
		t.Error("the app asks for a permission or for channels")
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
