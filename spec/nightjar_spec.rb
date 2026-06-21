# frozen_string_literal: true

RSpec.describe Nightjar do
  it "has a version number" do
    expect(Nightjar::VERSION).not_to be nil
  end

  it "advances through line steps in order" do
    script = Nightjar::Script.new([
      Nightjar::Line.new(text: "Wake up.", speaker: "Narrator"),
      Nightjar::Line.new(text: "The room is quiet.")
    ])

    session = Nightjar::Session.new(script)

    expect(session.current.text).to eq("Wake up.")
    expect(session.current.speaker).to eq("Narrator")

    session.advance
    expect(session.current.text).to eq("The room is quiet.")

    session.advance
    expect(session).to be_finished
  end

  it "jumps to a label when a choice option points to one" do
    script = Nightjar::Script.new([
      Nightjar::Choice.new(
        prompt: "Where do you go?",
        options: [
          { id: :town, text: "Go to town", goto: :town },
          { id: :forest, text: "Head into the forest", goto: :forest }
        ]
      ),
      Nightjar::Label.new(:town),
      Nightjar::Line.new(text: "You arrive at the market."),
      Nightjar::Label.new(:forest),
      Nightjar::Line.new(text: "The trees close in around you.")
    ])

    session = Nightjar::Session.new(script)
    selected = session.advance(choice: :forest)

    expect(selected.id).to eq(:forest)
    expect(session.current.text).to eq("The trees close in around you.")
  end

  it "rejects unknown choices" do
    script = Nightjar::Script.new([
      Nightjar::Choice.new(
        prompt: "Choose.",
        options: [{ id: :yes, text: "Yes" }]
      )
    ])

    session = Nightjar::Session.new(script)

    expect { session.advance(choice: :no) }
      .to raise_error(ArgumentError, "unknown choice: no")
  end
end
