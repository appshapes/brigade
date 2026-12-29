//go:build !windows

package ci_test

import (
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"testing"

	"github.com/appshapes/brigade/internal/testutil"
)

// museTree lays out the Muse Code package of card 88 in the throwaway tree:
// the real muse/brigade/ files (manifest, wrappers, skills) and the real
// bootstrap under both bin/ directories, with the pre-release pins, every
// executable recorded 100755 as the repository records it.
func (tr *tree) museTree() {
	tr.t.Helper()
	repo := testutil.RepoRoot(tr.t)
	copyFile := func(rel string) {
		body, err := os.ReadFile(filepath.Join(repo, rel))
		if err != nil {
			tr.t.Fatalf("reading %s: %v", rel, err)
		}
		tr.write(rel, string(body))
	}
	copyFile("plugin/bin/brigade")
	tr.write("plugin/bin/VERSION", "0.0.0\n")
	tr.write("plugin/bin/checksums.txt", "")
	copyFile("muse/brigade/bin/brigade")
	tr.write("muse/brigade/bin/VERSION", "0.0.0\n")
	tr.write("muse/brigade/bin/checksums.txt", "")
	for _, rel := range []string{
		"muse/brigade/hooks/session-start.sh", "muse/brigade/hooks/prompt.sh", "muse/brigade/hooks/session-end.sh", "muse/brigade/hooks/stop.sh",
		"muse/brigade/skills/team-messaging/SKILL.md", "muse/brigade/skills/sessions/SKILL.md",
		"muse/brigade/skills/setup/SKILL.md", "muse/brigade/skills/join/SKILL.md", "muse/brigade/skills/update/SKILL.md",
		"muse/brigade/skills/email/SKILL.md", "muse/brigade/skills/slack/SKILL.md", "muse/brigade/skills/msteams/SKILL.md", "muse/brigade/skills/quiet/SKILL.md", "muse/brigade/skills/subscribe/SKILL.md", "muse/brigade/README.md",
		"muse/brigade/skills/work-items/SKILL.md", "muse/brigade/skills/work-item/SKILL.md", "muse/brigade/skills/work-item-start/SKILL.md",
		"muse/brigade/skills/whoami/SKILL.md", "muse/brigade/skills/work-item-next/SKILL.md", "muse/brigade/skills/move/SKILL.md", "muse/brigade/skills/board-people/SKILL.md", "muse/brigade/skills/decision/SKILL.md", "muse/brigade/skills/project/SKILL.md",
	} {
		copyFile(rel)
	}
	manifest, err := os.ReadFile(filepath.Join(repo, "muse/brigade/.muse-plugin/plugin.json"))
	if err != nil {
		tr.t.Fatalf("reading the manifest: %v", err)
	}
	// The pre-release pin: the manifest's version must equal bin/VERSION.
	tr.write("muse/brigade/.muse-plugin/plugin.json", replaceVersion(string(manifest), "0.0.0"))
	// The Muse marketplace catalog (card 115), pinned like the package. Its digest only has to be shaped like
	// one here: the script checks the catalog's shape, and the digest's value is cmd/brigade-muse-digest's
	// (muse_digest_test.go, internal/musedigest).
	tr.write("marketplace.json", catalogJSON("0.0.0", digestA))
	tr.git("add", "plugin", "muse", "marketplace.json")
	for _, exe := range []string{"plugin/bin/brigade", "muse/brigade/bin/brigade",
		"muse/brigade/hooks/session-start.sh", "muse/brigade/hooks/prompt.sh", "muse/brigade/hooks/session-end.sh", "muse/brigade/hooks/stop.sh"} {
		tr.git("update-index", "--add", "--chmod=+x", exe)
		//nolint:gosec // G302: the fixtures must be executable for the check's own -x assertion
		if err := os.Chmod(filepath.Join(tr.root, exe), 0o700); err != nil {
			tr.t.Fatalf("chmod: %v", err)
		}
	}
}

// replaceVersion rewrites the manifest's one `"version": "…"` line.
func replaceVersion(manifest, version string) string {
	lines := strings.Split(manifest, "\n")
	for i, l := range lines {
		if strings.HasPrefix(strings.TrimSpace(l), `"version":`) {
			lines[i] = `  "version": "` + version + `",`
		}
	}
	return strings.Join(lines, "\n")
}

// replaceOnce replaces the first occurrence of old in s, and fails the
// caller's test through a panic-free zero change when old is absent — the
// assertion that follows then names what was expected.
func replaceOnce(s, old, replacement string) string { return strings.Replace(s, old, replacement, 1) }

func TestMusePluginCheck(t *testing.T) {
	t.Parallel()

	t.Run("the real repository passes", func(t *testing.T) {
		t.Parallel()
		onceInCI(t, "make muse-plugin-check")
		root := testutil.RepoRoot(t)
		r := runPackageCheck(t, "muse-code", root, baseEnv(t, t.TempDir()))
		wantPass(t, r, "all checks passed", "their own wrapper")
	})

	t.Run("the pre-release fixture passes", func(t *testing.T) {
		t.Parallel()
		tr := newTree(t)
		tr.museTree()
		r := runPackageCheck(t, "muse-code", tr.root, tr.env())
		wantPass(t, r, "all checks passed")
	})

	t.Run("a stray file under muse/brigade/ fails", func(t *testing.T) {
		t.Parallel()
		tr := newTree(t)
		tr.museTree()
		tr.write("muse/brigade/hooks/.DS_Store", "junk\n")
		r := runPackageCheck(t, "muse-code", tr.root, tr.env())
		wantFail(t, r, "not allow-listed under muse/brigade/")
	})

	// The allowlist lets any file sit beside a skill, and an ignored one is invisible to `git status`: Muse and
	// the digest would count it, and no clone would hold it (card 114).
	t.Run("an allow-listed file git does not track fails", func(t *testing.T) {
		t.Parallel()
		tr := newTree(t)
		tr.museTree()
		tr.write(".gitignore", ".DS_Store\n")
		tr.write("muse/brigade/skills/join/.DS_Store", "junk\n")
		r := runPackageCheck(t, "muse-code", tr.root, tr.env())
		wantFail(t, r, "git does not track these under muse/brigade/", "muse/brigade/skills/join/.DS_Store")
	})

	t.Run("a bootstrap that differs from the Claude package's fails", func(t *testing.T) {
		t.Parallel()
		tr := newTree(t)
		tr.museTree()
		tr.write("muse/brigade/bin/VERSION", "0.0.0\n# drift\n")
		r := runPackageCheck(t, "muse-code", tr.root, tr.env())
		wantFail(t, r, "differs from plugin/bin/VERSION")
	})

	t.Run("a manifest version that is not the pin fails", func(t *testing.T) {
		t.Parallel()
		tr := newTree(t)
		tr.museTree()
		manifest, err := os.ReadFile(filepath.Join(tr.root, "muse/brigade/.muse-plugin/plugin.json"))
		if err != nil {
			t.Fatal(err)
		}
		tr.write("muse/brigade/.muse-plugin/plugin.json", replaceVersion(string(manifest), "9.9.9"))
		r := runPackageCheck(t, "muse-code", tr.root, tr.env())
		wantFail(t, r, "!= muse/brigade/bin/VERSION")
	})

	t.Run("a manifest carrying userConfig fails", func(t *testing.T) {
		t.Parallel()
		tr := newTree(t)
		tr.museTree()
		manifest, err := os.ReadFile(filepath.Join(tr.root, "muse/brigade/.muse-plugin/plugin.json"))
		if err != nil {
			t.Fatal(err)
		}
		tr.write("muse/brigade/.muse-plugin/plugin.json", replaceOnce(string(manifest), `"capabilities": {`, `"userConfig": {}, "capabilities": {`))
		r := runPackageCheck(t, "muse-code", tr.root, tr.env())
		wantFail(t, r, "member Muse does not run")
	})

	t.Run("two hooks sharing one wrapper fail", func(t *testing.T) {
		t.Parallel()
		tr := newTree(t)
		tr.museTree()
		manifest, err := os.ReadFile(filepath.Join(tr.root, "muse/brigade/.muse-plugin/plugin.json"))
		if err != nil {
			t.Fatal(err)
		}
		tr.write("muse/brigade/.muse-plugin/plugin.json", replaceOnce(string(manifest), `["hooks/prompt.sh"]`, `["hooks/session-start.sh"]`))
		r := runPackageCheck(t, "muse-code", tr.root, tr.env())
		wantFail(t, r, "share one source")
	})

	t.Run("a wrapper naming a subcommand the binary lacks fails", func(t *testing.T) {
		t.Parallel()
		tr := newTree(t)
		tr.museTree()
		tr.write("muse/brigade/hooks/prompt.sh", "#!/bin/sh\nset -u\ncase $0 in */*) dir=${0%/*} ;; *) dir=. ;; esac\nexec \"$dir/../bin/brigade\" hook start --host muse \"$@\"\n")
		r := runPackageCheck(t, "muse-code", tr.root, tr.env())
		wantFail(t, r, "'start'", "does not implement")
	})

	t.Run("a wrapper that does not name its host fails", func(t *testing.T) {
		t.Parallel()
		tr := newTree(t)
		tr.museTree()
		tr.write("muse/brigade/hooks/prompt.sh", "#!/bin/sh\nset -u\ncase $0 in */*) dir=${0%/*} ;; *) dir=. ;; esac\nexec \"$dir/../bin/brigade\" hook prompt \"$@\"\n")
		r := runPackageCheck(t, "muse-code", tr.root, tr.env())
		wantFail(t, r, "--host muse")
	})

	t.Run("a symlink under muse/ fails", func(t *testing.T) {
		t.Parallel()
		tr := newTree(t)
		tr.museTree()
		if err := os.Symlink("../../plugin/README.md", filepath.Join(tr.root, "muse/brigade/README.md")); err != nil {
			if removeErr := os.Remove(filepath.Join(tr.root, "muse/brigade/README.md")); removeErr != nil {
				t.Fatal(removeErr)
			}
			if err := os.Symlink("../../plugin/README.md", filepath.Join(tr.root, "muse/brigade/README.md")); err != nil {
				t.Fatal(err)
			}
		}
		r := runPackageCheck(t, "muse-code", tr.root, tr.env())
		wantFail(t, r, "symlink")
	})

	t.Run("a skill declaring disable-model-invocation fails", func(t *testing.T) {
		t.Parallel()
		tr := newTree(t)
		tr.museTree()
		tr.write("muse/brigade/skills/update/SKILL.md", "---\nname: update\ndisable-model-invocation: true\n---\n# x\n")
		r := runPackageCheck(t, "muse-code", tr.root, tr.env())
		wantFail(t, r, "disable-model-invocation")
	})

	// Card 248: Muse loads only the skills its manifest names, so a skill directory the manifest leaves out ships
	// and is never offered, as card 167's subscribe skill was.
	t.Run("a skill the manifest does not name fails", func(t *testing.T) {
		t.Parallel()
		tr := newTree(t)
		tr.museTree()
		tr.write("muse/brigade/skills/extra/SKILL.md", "---\nname: extra\n---\n# x\n")
		tr.git("add", "muse/brigade/skills/extra/SKILL.md")
		r := runPackageCheck(t, "muse-code", tr.root, tr.env())
		wantFail(t, r, "does not name these skills", "skills/extra/SKILL.md")
	})

	// The manifest text, rewritten: an entry under another id, or the same skill twice, is offered wrongly by Muse.
	rewriteManifest := func(t *testing.T, tr *tree, from, to string) {
		t.Helper()
		p := filepath.Join(tr.root, "muse/brigade/.muse-plugin/plugin.json")
		data, err := os.ReadFile(p)
		if err != nil {
			t.Fatal(err)
		}
		if !strings.Contains(string(data), from) {
			t.Fatalf("the manifest has no %q", from)
		}
		tr.write("muse/brigade/.muse-plugin/plugin.json", strings.Replace(string(data), from, to, 1))
	}

	t.Run("a skill under an id that is not its directory's name fails", func(t *testing.T) {
		t.Parallel()
		tr := newTree(t)
		tr.museTree()
		rewriteManifest(t, tr, `"id": "whoami"`, `"id": "who-ami"`)
		r := runPackageCheck(t, "muse-code", tr.root, tr.env())
		wantFail(t, r, "with the id who-ami")
	})

	t.Run("a skill named twice fails", func(t *testing.T) {
		t.Parallel()
		tr := newTree(t)
		tr.museTree()
		rewriteManifest(t, tr, `{ "id": "whoami", "path": "skills/whoami/SKILL.md" }`,
			`{ "id": "whoami", "path": "skills/whoami/SKILL.md" },`+"\n"+`      { "id": "whoami", "path": "skills/whoami/SKILL.md" }`)
		r := runPackageCheck(t, "muse-code", tr.root, tr.env())
		wantFail(t, r, "more than once", "skills/whoami/SKILL.md")
	})

	// The marketplace catalog (card 115), check 10.

	t.Run("a missing catalog fails", func(t *testing.T) {
		t.Parallel()
		tr := newTree(t)
		tr.museTree()
		if err := os.Remove(filepath.Join(tr.root, "marketplace.json")); err != nil {
			t.Fatal(err)
		}
		r := runPackageCheck(t, "muse-code", tr.root, tr.env())
		wantFail(t, r, "missing marketplace.json")
	})

	t.Run("a catalog version that is not the pin fails", func(t *testing.T) {
		t.Parallel()
		tr := newTree(t)
		tr.museTree()
		tr.write("marketplace.json", catalogJSON("9.9.9", digestA))
		r := runPackageCheck(t, "muse-code", tr.root, tr.env())
		wantFail(t, r, "marketplace.json version '9.9.9' != muse/brigade/bin/VERSION")
	})

	t.Run("a catalog that does not point at muse/brigade fails", func(t *testing.T) {
		t.Parallel()
		tr := newTree(t)
		tr.museTree()
		tr.write("marketplace.json", replaceOnce(catalogJSON("0.0.0", digestA), `"source": "muse/brigade"`, `"source": "codex/brigade"`))
		r := runPackageCheck(t, "muse-code", tr.root, tr.env())
		wantFail(t, r, "does not point at muse/brigade")
	})

	t.Run("a catalog digest that is not a sha256 fails", func(t *testing.T) {
		t.Parallel()
		tr := newTree(t)
		tr.museTree()
		tr.write("marketplace.json", catalogJSON("0.0.0", "sha256:tooshort"))
		r := runPackageCheck(t, "muse-code", tr.root, tr.env())
		wantFail(t, r, `carries no "digest"`)
	})

}

// TestMuseStopWrapperWaitsForItsRelease (work item 679, ADR 0088): Muse
// installs the package from master, so the stop hook can stand beside the
// binary of 0.68.0, which has no ask for the monitor. The wrapper runs
// nothing until the pin moves.
func TestMuseStopWrapperWaitsForItsRelease(t *testing.T) {
	t.Parallel()
	body, err := os.ReadFile(filepath.Join(testutil.RepoRoot(t), "muse/brigade/hooks/stop.sh"))
	if err != nil {
		t.Fatal(err)
	}
	for version, want := range map[string]string{"0.68.0": "", "0.69.0": "hook stop --host muse\n"} {
		dir := t.TempDir()
		for _, sub := range []string{"hooks", "bin"} {
			if err := os.Mkdir(filepath.Join(dir, sub), 0o700); err != nil {
				t.Fatal(err)
			}
		}
		if err := os.WriteFile(filepath.Join(dir, "bin/VERSION"), []byte(version+"\n"), 0o600); err != nil {
			t.Fatal(err)
		}
		testutil.WriteExecutable(t, filepath.Join(dir, "bin/brigade"), []byte("#!/bin/sh\necho \"$@\"\n"))
		wrapper := filepath.Join(dir, "hooks/stop.sh")
		testutil.WriteExecutable(t, wrapper, body)
		out, err := exec.CommandContext(t.Context(), "/bin/sh", wrapper).CombinedOutput() //nolint:gosec // G204: the wrapper's copy under this test's own temp directory
		if err != nil || string(out) != want {
			t.Errorf("beside %s: %q, %v; want %q", version, out, err, want)
		}
	}
}
