// Package limits says how long a call may take and how a written file is flushed, in what ships and in the program
// that the tests build (work item 827, ADR 0149).
//
// A limit that ends a call is written as a constant with [Times] in it, `8 * limits.Times * time.Second`, where the limit is used.
// Times is 1, and 20 with the build tag `longlimits`, which the Makefile's test lines set and no build of what ships does. A busy machine
// then ends no call that only waits for its turn. Nothing outside the build can set it.
//
// An interval, a pause and a window are no limit and stay as they are, and so do the limits that are long already: one HTTP request
// of an adapter, a SessionStart hook, and whatever has a minute or more. Of two limits of which one has to outlast the other, both are
// multiplied or neither is. The shipped numbers are listed in testdata/shipped.txt, which a test compares with the source.
//
// The tests are to run on the shipped limits again once they have a machine of their own (the owner, decision
// `827 07dfb464`): the tag leaves the Makefile then.
package limits
