package hook

import "testing"

func TestCodexFooterUnsupported(t *testing.T) {
	if c, err := dialCodex(t.Context(), "", 1); err == nil || c != nil {
		t.Fatal("expected refusal")
	}
}
