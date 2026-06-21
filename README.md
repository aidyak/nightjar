# Nightjar

Nightjar is a small visual novel engine for Ruby. The first milestone is intentionally narrow: a script made from dialogue lines and choices, plus a session object that advances through the story and handles simple branching.

## Usage

```ruby
require "nightjar"

script = Nightjar::Script.new([
  Nightjar::Line.new(text: "The rain has not stopped.", speaker: "Narrator"),
  Nightjar::Choice.new(
    prompt: "What do you do?",
    options: [
      { id: :wait, text: "Wait here" },
      { id: :run, text: "Run for the station", goto: :station }
    ]
  ),
  Nightjar::Line.new(text: "You stay under the eaves."),
  Nightjar::Label.new(:station),
  Nightjar::Line.new(text: "You sprint through the rain.")
])

session = Nightjar::Session.new(script)
session.current #=> #<Nightjar::Line ...>
session.advance
session.current #=> #<Nightjar::Choice ...>
session.advance(choice: :run)
session.current.text #=> "You sprint through the rain."
```

Current scope:

- `Nightjar::Line` represents a single line of dialogue or narration.
- `Nightjar::Choice` presents a prompt and a list of options.
- `Nightjar::Label` marks a jump target for branching.
- `Nightjar::Session` tracks playback state for one run through a script.

## Development

After checking out the repo, run `bin/setup` to install dependencies. Then run `bundle exec rspec` to execute the test suite.

Planned next steps:

- Scene and asset concepts.
- Save/load state serialization.
- A renderer layer on top of the script/session core.
