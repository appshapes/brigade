package boardcases

import (
	"bytes"
	"io/fs"
	"path"
	"slices"
	"strings"
	"time"
)

// memory is a tree of files that is on no disk, by path. Each directory
// knows its own entries, so reading 20,000 of them is one step each: the
// file system of testing/fstest looks through every file for every one.
type memory map[string]*node

// A node is a file, or a directory with its entries.
type node struct {
	name    string
	dir     bool
	content []byte
	entries map[string]*node
}

func (m memory) put(name string, content []byte) error {
	m.add(name, &node{name: path.Base(name), content: content})
	return nil
}

func (m memory) add(name string, n *node) {
	m[name] = n
	if name == "." {
		return
	}
	parent := path.Dir(name)
	if m[parent] == nil {
		m.add(parent, &node{name: path.Base(parent), dir: true, entries: map[string]*node{}})
	}
	m[parent].entries[n.name] = n
}

func (m memory) Open(name string) (fs.File, error) {
	n := m[name]
	if n == nil {
		return nil, &fs.PathError{Op: "open", Path: name, Err: fs.ErrNotExist}
	}
	return &opened{node: n, Reader: bytes.NewReader(n.content)}, nil
}

func (m memory) ReadDir(name string) ([]fs.DirEntry, error) {
	n := m[name]
	if n == nil || !n.dir {
		return nil, &fs.PathError{Op: "readdir", Path: name, Err: fs.ErrNotExist}
	}
	entries := make([]fs.DirEntry, 0, len(n.entries))
	for _, one := range n.entries {
		entries = append(entries, fs.FileInfoToDirEntry(one))
	}
	slices.SortFunc(entries, func(x, y fs.DirEntry) int { return strings.Compare(x.Name(), y.Name()) })
	return entries, nil
}

// opened is a file that somebody reads.
type opened struct {
	node *node
	*bytes.Reader
}

func (o *opened) Stat() (fs.FileInfo, error) { return o.node, nil }
func (o *opened) Close() error               { return nil }

func (n *node) Name() string       { return n.name }
func (n *node) Size() int64        { return int64(len(n.content)) }
func (n *node) ModTime() time.Time { return time.Time{} }
func (n *node) IsDir() bool        { return n.dir }
func (n *node) Sys() any           { return nil }
func (n *node) Mode() fs.FileMode {
	if n.dir {
		return fs.ModeDir | 0o700
	}
	return 0o600
}
