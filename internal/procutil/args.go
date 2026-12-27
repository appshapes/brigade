package procutil

import (
	"errors"
	"fmt"
)

// Args is the argument vector a process was started with, its own name
// first. It is for one comparison in memory: an argv can hold what its
// owner typed, so a caller never logs, stores or prints it. An error
// answers a pid that is gone, another user's process where the kernel
// refuses it, and a platform this is not written for (Windows).
func Args(pid int) ([]string, error) {
	if pid <= 0 {
		return nil, ErrInvalidPID
	}
	args, err := queryArgs(pid)
	if err != nil {
		return nil, fmt.Errorf("procutil: the arguments of pid %d: %w", pid, err)
	}
	return args, nil
}

var errArgs = errors.New("not readable")
