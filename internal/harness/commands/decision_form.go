package commands

import (
	"regexp"
	"slices"
	"strings"

	"github.com/appshapes/brigade/internal/harness/doing"
	"github.com/appshapes/brigade/internal/harness/workitem"
	"github.com/appshapes/brigade/internal/protocol"
)

// The lines that a decision is written in (work item 610, ADR 0071). Each
// begins with a word of the form and a colon, a text goes on over the lines
// after it, and nothing is guessed: what is no such line is refused with its
// number.

// The words of the form.
const (
	formQuestion    = "question"
	formOption      = "option"
	formRecommended = "recommended"
	formChosen      = "chosen"
	formTurnedDown  = "turned down"
	formAnswer      = "answer"
	formLink        = "link"
	formNext        = "next"

	formNothing = "nothing"
)

// The details.reason values of the form.
const (
	ReasonDecisionForm = "decision_form"
	ReasonAnswerNeeded = "answer_needed"
)

// decisionReadLimit is what a decision may have on stdin.
const decisionReadLimit = workitem.MaxChangeBytes

var (
	formLine    = regexp.MustCompile(`(?i)^(question|option|recommended|chosen|turned down|answer|link|next)[ \t]*:[ \t]*`)
	formEscaped = regexp.MustCompile(`(?i)^\\+(question|option|recommended|chosen|turned down|answer|link|next)[ \t]*:`)
)

// optionSaid is one option as the lines say it.
type optionSaid struct {
	workitem.DecisionOption

	turned bool
}

// formNextLine is one `next`: whom or what is waited on, and for what.
type formNextLine struct {
	line     int
	who, why string
}

// decisionForm is what the lines said.
type decisionForm struct {
	question, answer string
	options          []optionSaid
	links            []string
	// next is what is waited on now; said is whether anybody said it, and
	// `next: nothing` is said with none.
	next []formNextLine
	said bool
}

// beginsAsForm reports whether the text begins as the form does.
func beginsAsForm(raw string) bool { return formLine.MatchString(strings.TrimLeft(raw, "\r\n\t ")) }

func formRefused(line int, field, reason, why string) *protocol.Error {
	return &protocol.Error{Code: protocol.CodeInvalidInput, Message: "line " + itoa(line) + ": " + why + "; nothing was written", Details: map[string]string{"field": field, "line": itoa(line), "reason": reason}}
}

// readDecisionForm reads the lines. A question is refused where the board has
// it already.
func readDecisionForm(raw, secret string, question bool) (*decisionForm, error) {
	type value struct {
		word, text string
		line       int
	}
	var values []value
	for i, l := range strings.Split(strings.TrimRight(strings.ReplaceAll(raw, "\r\n", "\n"), "\n"), "\n") {
		if m := formLine.FindStringSubmatch(l); m != nil {
			values = append(values, value{strings.ToLower(m[1]), l[len(m[0]):], i + 1})
			continue
		}
		if len(values) == 0 {
			if strings.TrimSpace(l) == "" {
				continue
			}
			return nil, formRefused(i+1, "text", ReasonDecisionForm, "it begins with none of the words a decision is written in, each at the beginning of a line with a colon after it: question, option, recommended, chosen, turned down, answer, link, next")
		}
		if formEscaped.MatchString(l) {
			l = l[1:]
		}
		values[len(values)-1].text += "\n" + l
	}
	f := &decisionForm{}
	for _, v := range values {
		if err := f.take(v.word, v.text, v.line, secret); err != nil {
			return nil, err
		}
		if v.word == formQuestion && !question {
			return nil, formRefused(v.line, formQuestion, ReasonDecisionForm, "the question is on the board already, so an answer has no question line")
		}
	}
	if len(f.options) > workitem.MaxDecisionOptions {
		return nil, &protocol.Error{Code: protocol.CodeInvalidInput, Message: "a decision has at most " + itoa(workitem.MaxDecisionOptions) + " options; nothing was written", Details: map[string]string{"field": formOption, "reason": ReasonTooManyOptions, "limit": itoa(workitem.MaxDecisionOptions)}}
	}
	return f, nil
}

func (f *decisionForm) take(word, raw string, line int, secret string) error {
	text, why, divided := cutFormLine(raw, word != formQuestion && word != formAnswer && word != formLink)
	most := map[string]int{formQuestion: workitem.MaxDecisionChars, formAnswer: workitem.MaxDecisionChars, formLink: workitem.MaxDecisionLink, formNext: protocol.MaxHumanLabelChars}[word]
	if most == 0 {
		most = workitem.MaxOptionChars
	}
	clean := func(raw string, most int) (string, error) {
		text, reason := workitem.CleanBlock(raw, most, secret)
		if reason == doing.ReasonEmpty {
			return "", formRefused(line, word, reason, "nothing stands after `"+word+":`")
		}
		if reason != "" {
			return "", formRefused(line, word, reason, textError(word, reason, most).Message)
		}
		return text, nil
	}
	text, err := clean(text, most)
	if err != nil {
		return err
	}
	if divided {
		most = workitem.MaxOptionChars
		if word == formNext {
			most = workitem.MaxWaitChars
		}
		if why, err = clean(why, most); err != nil {
			return err
		}
	}
	twice := func(had string) error {
		if had != "" {
			return formRefused(line, word, ReasonDecisionForm, "there is a second `"+word+":`; a line of a text that begins with a word of the form is written with a \\ before it")
		}
		return nil
	}
	switch word {
	case formQuestion:
		err = twice(f.question)
		f.question = text
	case formAnswer:
		err = twice(f.answer)
		f.answer = text
	case formLink:
		if text = workitem.Line(text); !slices.Contains(f.links, text) {
			f.links = append(f.links, text)
		}
		if len(f.links) > workitem.MaxDecisionLinks {
			err = formRefused(line, word, ReasonTooMany, "a decision has at most "+itoa(workitem.MaxDecisionLinks)+" links")
		}
	case formNext:
		nothing := strings.EqualFold(text, formNothing) && !divided
		if nothing && len(f.next) > 0 || f.said && len(f.next) == 0 {
			return formRefused(line, word, ReasonNoneAlone, "`next: nothing` says that nothing is waited on: write it alone")
		}
		f.said = true
		if !nothing {
			f.next = append(f.next, formNextLine{line: line, who: text, why: why})
		}
		if len(f.next) > workitem.MaxWaits {
			err = formRefused(line, word, ReasonTooMany, "a work item waits on at most "+itoa(workitem.MaxWaits)+" things")
		}
	default:
		err = f.option(word, text, why, line)
	}
	return err
}

// option takes a line of an option: several lines may say things of one, which
// is found by its words.
func (f *decisionForm) option(word, text, why string, line int) error {
	i := slices.IndexFunc(f.options, func(o optionSaid) bool { return sameOption(o.Text, text) })
	if i < 0 {
		i = len(f.options)
		f.options = append(f.options, optionSaid{DecisionOption: workitem.DecisionOption{Text: text}})
	}
	o := &f.options[i]
	switch word {
	case formRecommended:
		o.Recommended = true
	case formChosen:
		o.Chosen = true
	case formTurnedDown:
		o.turned = true
	}
	if o.Chosen && o.turned {
		return formRefused(line, word, ReasonDecisionForm, "one option is both chosen and turned down")
	}
	if why != "" && o.Why != "" && why != o.Why {
		return formRefused(line, word, ReasonDecisionForm, "one option has two texts of why")
	}
	if why != "" {
		o.Why = why
	}
	return nil
}

func sameOption(a, b string) bool { return strings.EqualFold(workitem.Line(a), workitem.Line(b)) }

// cutFormLine divides a value at its first ` | `, and gives ` \| ` back as what
// it stands for.
func cutFormLine(raw string, divides bool) (text, why string, divided bool) {
	text = raw
	if divides {
		text, why, divided = strings.Cut(raw, " | ")
	}
	plain := func(s string) string { return strings.ReplaceAll(s, ` \| `, " | ") }
	return plain(text), plain(why), divided
}

// answered is the options of an answer to those that were put: what the lines
// say of each, in the words it was put in, and, once one is chosen, the others
// as turned down.
func (f *decisionForm) answered(put []workitem.DecisionOption) []workitem.DecisionOption {
	var out []workitem.DecisionOption
	chosen := slices.ContainsFunc(f.options, func(o optionSaid) bool { return o.Chosen })
	for _, had := range put {
		i := slices.IndexFunc(f.options, func(o optionSaid) bool { return sameOption(o.Text, had.Text) })
		if i < 0 && !chosen {
			continue
		}
		one := workitem.DecisionOption{Text: had.Text, Recommended: had.Recommended}
		if i >= 0 {
			said := f.options[i]
			one.Recommended, one.Chosen, one.Why = had.Recommended || said.Recommended, said.Chosen, said.Why
		}
		out = append(out, one)
	}
	for _, o := range f.options {
		if !slices.ContainsFunc(put, func(had workitem.DecisionOption) bool { return sameOption(o.Text, had.Text) }) {
			out = append(out, o.DecisionOption)
		}
	}
	// Where they are too many together, the question alone keeps those of which
	// the lines say nothing.
	for i := len(out) - 1; i >= 0 && len(out) > workitem.MaxDecisionOptions; i-- {
		if !slices.ContainsFunc(f.options, func(o optionSaid) bool { return sameOption(o.Text, out[i].Text) }) {
			out = slices.Delete(out, i, i+1)
		}
	}
	return out
}

// answers reports whether the lines decide anything.
func (f *decisionForm) answers() bool {
	return f.answer != "" || slices.ContainsFunc(f.options, func(o optionSaid) bool { return o.Chosen })
}
