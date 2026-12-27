package hook

import (
	"context"
	"net"
	"os"
)

func dialCodex(context.Context, string, int) (net.Conn, error) { return nil, os.ErrPermission }
