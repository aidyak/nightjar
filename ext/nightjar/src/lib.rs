use std::{cell::RefCell, collections::HashMap};

use magnus::{
    method,
    prelude::*,
    scan_args::{get_kwargs, scan_args},
    typed_data::Obj,
    Error, ExceptionClass, Module, RArray, RClass, RHash, RModule, Ruby, Symbol, Value,
};

#[derive(Clone, Debug)]
struct LineData {
    speaker: Option<String>,
    text: String,
}

#[derive(Clone, Debug)]
struct ChoiceOptionData {
    id: String,
    text: String,
    goto: Option<String>,
}

#[derive(Clone, Debug)]
struct ChoiceData {
    prompt: String,
    options: Vec<ChoiceOptionData>,
}

#[derive(Clone, Debug)]
struct LabelData {
    name: String,
}

#[derive(Clone, Debug)]
enum StepData {
    Line(LineData),
    Choice(ChoiceData),
    Label(LabelData),
}

#[derive(Clone, Debug)]
struct ScriptData {
    steps: Vec<StepData>,
    labels: HashMap<String, usize>,
}

#[derive(Clone, Debug)]
struct SessionState {
    script: ScriptData,
    index: usize,
}

#[magnus::wrap(class = "Nightjar::Line", free_immediately)]
#[derive(Clone, Debug)]
struct Line {
    data: LineData,
}

#[magnus::wrap(class = "Nightjar::ChoiceOption", free_immediately)]
#[derive(Clone, Debug)]
struct ChoiceOption {
    data: ChoiceOptionData,
}

#[magnus::wrap(class = "Nightjar::Choice", free_immediately)]
#[derive(Clone, Debug)]
struct Choice {
    data: ChoiceData,
}

#[magnus::wrap(class = "Nightjar::Label", free_immediately)]
#[derive(Clone, Debug)]
struct Label {
    data: LabelData,
}

#[magnus::wrap(class = "Nightjar::Script", free_immediately)]
#[derive(Clone, Debug)]
struct Script {
    data: ScriptData,
}

#[magnus::wrap(class = "Nightjar::Session", free_immediately)]
struct Session {
    state: RefCell<SessionState>,
}

impl Line {
    fn text(&self) -> String {
        self.data.text.clone()
    }

    fn speaker(&self) -> Option<String> {
        self.data.speaker.clone()
    }
}

impl ChoiceOption {
    fn text(&self) -> String {
        self.data.text.clone()
    }

    fn id(ruby: &Ruby, rb_self: &Self) -> Symbol {
        ruby.to_symbol(&rb_self.data.id)
    }

    fn goto(ruby: &Ruby, rb_self: &Self) -> Option<Symbol> {
        rb_self.data.goto.as_ref().map(|label| ruby.to_symbol(label))
    }
}

impl Choice {
    fn prompt(&self) -> String {
        self.data.prompt.clone()
    }

    fn options(ruby: &Ruby, rb_self: &Self) -> Result<RArray, Error> {
        choice_options_to_array(ruby, &rb_self.data.options)
    }

    fn option(ruby: &Ruby, rb_self: &Self, id: Value) -> Result<Obj<ChoiceOption>, Error> {
        let id = identifier_from_value(ruby, id)?;
        let option = rb_self
            .data
            .options
            .iter()
            .find(|option| option.id == id)
            .ok_or_else(|| arg_error(ruby, format!("unknown choice: {}", id)))?;
        Ok(ruby.obj_wrap(ChoiceOption {
            data: option.clone(),
        }))
    }
}

impl Label {
    fn name(ruby: &Ruby, rb_self: &Self) -> Symbol {
        ruby.to_symbol(&rb_self.data.name)
    }
}

impl Script {
    fn steps(ruby: &Ruby, rb_self: &Self) -> Result<RArray, Error> {
        steps_to_array(ruby, &rb_self.data.steps)
    }

    fn position_for(ruby: &Ruby, rb_self: &Self, label_name: Value) -> Result<usize, Error> {
        let label_name = identifier_from_value(ruby, label_name)?;
        rb_self
            .data
            .labels
            .get(&label_name)
            .copied()
            .ok_or_else(|| arg_error(ruby, format!("unknown label: {}", label_name)))
    }
}

impl Session {
    fn current(ruby: &Ruby, rb_self: &Self) -> Result<Value, Error> {
        let state = rb_self.state.borrow();
        match state.script.steps.get(state.index) {
            Some(step) => step_to_value(ruby, step),
            None => Ok(ruby.qnil().as_value()),
        }
    }

    fn finished(&self) -> bool {
        let state = self.state.borrow();
        state.index >= state.script.steps.len()
    }

    fn advance(ruby: &Ruby, rb_self: &Self, args: &[Value]) -> Result<Value, Error> {
        let args = scan_args::<(), (), (), (), RHash, ()>(args)?;
        let kwargs = get_kwargs::<_, (), (Option<Value>,), ()>(args.keywords, &[], &["choice"])?;
        let (choice,) = kwargs.optional;

        let mut state = rb_self.state.borrow_mut();
        if state.index >= state.script.steps.len() {
            return Err(finished_error(ruby, "script has already finished"));
        }

        match state.script.steps.get(state.index).cloned() {
            Some(StepData::Line(_)) => {
                if choice.is_some() {
                    return Err(arg_error(ruby, "line steps do not accept choices"));
                }

                state.index = skip_labels(&state.script.steps, state.index + 1);
                Ok(ruby.qnil().as_value())
            }
            Some(StepData::Choice(choice_step)) => {
                let choice_value =
                    choice.ok_or_else(|| arg_error(ruby, "choice is required for choice steps"))?;
                let choice_id = identifier_from_value(ruby, choice_value)?;
                let selected = choice_step
                    .options
                    .iter()
                    .find(|option| option.id == choice_id)
                    .cloned()
                    .ok_or_else(|| arg_error(ruby, format!("unknown choice: {}", choice_id)))?;

                state.index = match selected.goto.as_ref() {
                    Some(label) => jump_to(ruby, &state.script, label)?,
                    None => skip_labels(&state.script.steps, state.index + 1),
                };

                Ok(ruby
                    .obj_wrap(ChoiceOption { data: selected })
                    .as_value())
            }
            Some(StepData::Label(_)) => unreachable!("labels are skipped before becoming current"),
            None => Ok(ruby.qnil().as_value()),
        }
    }
}

fn line_new(class: RClass, args: &[Value]) -> Result<Obj<Line>, Error> {
    let ruby = Ruby::get_with(class);
    let args = scan_args::<(), (), (), (), RHash, ()>(args)?;
    let kwargs = get_kwargs::<_, (String,), (Option<String>,), ()>(
        args.keywords,
        &["text"],
        &["speaker"],
    )?;
    let (text,) = kwargs.required;
    let (speaker,) = kwargs.optional;

    validate_presence(&ruby, "text", &text)?;

    Ok(ruby.obj_wrap_as(
        Line {
            data: LineData { speaker, text },
        },
        class,
    ))
}

fn choice_option_new(class: RClass, args: &[Value]) -> Result<Obj<ChoiceOption>, Error> {
    let ruby = Ruby::get_with(class);
    let args = scan_args::<(), (), (), (), RHash, ()>(args)?;
    let kwargs = get_kwargs::<_, (Value, String), (Option<Value>,), ()>(
        args.keywords,
        &["id", "text"],
        &["goto"],
    )?;
    let (id, text) = kwargs.required;
    let (goto,) = kwargs.optional;

    let id = identifier_from_value(&ruby, id)?;
    validate_presence(&ruby, "text", &text)?;
    let goto = goto
        .map(|value| identifier_from_value(&ruby, value))
        .transpose()?;

    Ok(ruby.obj_wrap_as(
        ChoiceOption {
            data: ChoiceOptionData { id, text, goto },
        },
        class,
    ))
}

fn choice_new(class: RClass, args: &[Value]) -> Result<Obj<Choice>, Error> {
    let ruby = Ruby::get_with(class);
    let args = scan_args::<(), (), (), (), RHash, ()>(args)?;
    let kwargs = get_kwargs::<_, (String, RArray), (), ()>(
        args.keywords,
        &["prompt", "options"],
        &[],
    )?;
    let (prompt, options) = kwargs.required;

    validate_presence(&ruby, "prompt", &prompt)?;
    if options.len() == 0 {
        return Err(arg_error(&ruby, "options must not be empty"));
    }

    let options = options
        .into_iter()
        .map(|value| choice_option_data_from_value(&ruby, value))
        .collect::<Result<Vec<_>, _>>()?;

    Ok(ruby.obj_wrap_as(
        Choice {
            data: ChoiceData { prompt, options },
        },
        class,
    ))
}

fn label_new(class: RClass, name: Value) -> Result<Obj<Label>, Error> {
    let ruby = Ruby::get_with(class);
    let name = identifier_from_value(&ruby, name)?;

    Ok(ruby.obj_wrap_as(
        Label {
            data: LabelData { name },
        },
        class,
    ))
}

fn script_new(class: RClass, steps: RArray) -> Result<Obj<Script>, Error> {
    let ruby = Ruby::get_with(class);
    let steps = steps
        .into_iter()
        .map(|value| step_data_from_value(&ruby, value))
        .collect::<Result<Vec<_>, _>>()?;
    let labels = build_labels(&ruby, &steps)?;

    Ok(ruby.obj_wrap_as(
        Script {
            data: ScriptData { steps, labels },
        },
        class,
    ))
}

fn session_new(class: RClass, script: Obj<Script>) -> Result<Obj<Session>, Error> {
    let ruby = Ruby::get_with(class);
    let initial_index = skip_labels(&script.data.steps, 0);
    Ok(ruby.obj_wrap_as(
        Session {
            state: RefCell::new(SessionState {
                script: script.data.clone(),
                index: initial_index,
            }),
        },
        class,
    ))
}

fn build_labels(ruby: &Ruby, steps: &[StepData]) -> Result<HashMap<String, usize>, Error> {
    let mut labels = HashMap::new();

    for (index, step) in steps.iter().enumerate() {
        if let StepData::Label(label) = step {
            if labels.insert(label.name.clone(), index).is_some() {
                return Err(arg_error(
                    ruby,
                    format!("duplicate label: {}", label.name),
                ));
            }
        }
    }

    Ok(labels)
}

fn step_data_from_value(ruby: &Ruby, value: Value) -> Result<StepData, Error> {
    if let Ok(line) = Obj::<Line>::try_convert(value) {
        return Ok(StepData::Line(line.data.clone()));
    }
    if let Ok(choice) = Obj::<Choice>::try_convert(value) {
        return Ok(StepData::Choice(choice.data.clone()));
    }
    if let Ok(label) = Obj::<Label>::try_convert(value) {
        return Ok(StepData::Label(label.data.clone()));
    }

    Err(arg_error(
        ruby,
        format!("unsupported step: {}", value.inspect()),
    ))
}

fn choice_option_data_from_value(ruby: &Ruby, value: Value) -> Result<ChoiceOptionData, Error> {
    if let Ok(option) = Obj::<ChoiceOption>::try_convert(value) {
        return Ok(option.data.clone());
    }

    let hash = RHash::try_convert(value)?;
    let kwargs = get_kwargs::<_, (Value, String), (Option<Value>,), ()>(hash, &["id", "text"], &["goto"])?;
    let (id, text) = kwargs.required;
    let (goto,) = kwargs.optional;

    let id = identifier_from_value(ruby, id)?;
    validate_presence(ruby, "text", &text)?;
    let goto = goto.map(|value| identifier_from_value(ruby, value)).transpose()?;

    Ok(ChoiceOptionData { id, text, goto })
}

fn identifier_from_value(ruby: &Ruby, value: Value) -> Result<String, Error> {
    if let Ok(symbol) = Symbol::try_convert(value) {
        return symbol.name().map(|name| name.into_owned());
    }

    let value = String::try_convert(value)?;
    validate_presence(ruby, "identifier", &value)?;
    Ok(value)
}

fn steps_to_array(ruby: &Ruby, steps: &[StepData]) -> Result<RArray, Error> {
    let array = ruby.ary_new_capa(steps.len());
    for step in steps {
        array.push(step_to_value(ruby, step)?)?;
    }
    Ok(array)
}

fn choice_options_to_array(ruby: &Ruby, options: &[ChoiceOptionData]) -> Result<RArray, Error> {
    let array = ruby.ary_new_capa(options.len());
    for option in options {
        array.push(
            ruby.obj_wrap(ChoiceOption {
                data: option.clone(),
            }),
        )?;
    }
    Ok(array)
}

fn step_to_value(ruby: &Ruby, step: &StepData) -> Result<Value, Error> {
    Ok(match step {
        StepData::Line(line) => ruby.obj_wrap(Line { data: line.clone() }).as_value(),
        StepData::Choice(choice) => ruby.obj_wrap(Choice { data: choice.clone() }).as_value(),
        StepData::Label(label) => ruby.obj_wrap(Label { data: label.clone() }).as_value(),
    })
}

fn jump_to(ruby: &Ruby, script: &ScriptData, label: &str) -> Result<usize, Error> {
    let position = script
        .labels
        .get(label)
        .copied()
        .ok_or_else(|| arg_error(ruby, format!("unknown label: {}", label)))?;
    Ok(skip_labels(&script.steps, position + 1))
}

fn skip_labels(steps: &[StepData], mut index: usize) -> usize {
    while matches!(steps.get(index), Some(StepData::Label(_))) {
        index += 1;
    }
    index
}

fn validate_presence(ruby: &Ruby, field: &str, value: &str) -> Result<(), Error> {
    if value.is_empty() {
        return Err(arg_error(ruby, format!("{field} must be provided")));
    }
    Ok(())
}

fn arg_error<T: Into<String>>(ruby: &Ruby, message: T) -> Error {
    Error::new(ruby.exception_arg_error(), message.into())
}

fn finished_error<T: Into<String>>(ruby: &Ruby, message: T) -> Error {
    let module: RModule = ruby
        .class_object()
        .const_get("Nightjar")
        .expect("Nightjar must exist");
    let finished = ExceptionClass::from_value(
        module
            .const_get("Finished")
            .expect("Nightjar::Finished must exist"),
    )
        .expect("Nightjar::Finished must be an exception class");
    Error::new(finished, message.into())
}

#[magnus::init]
fn init(ruby: &Ruby) -> Result<(), Error> {
    let module = ruby.define_module("Nightjar")?;

    let line_class = module.define_class("Line", ruby.class_object())?;
    line_class.undef_default_alloc_func();
    line_class.define_singleton_method("new", method!(line_new, -1))?;
    line_class.define_method("text", method!(Line::text, 0))?;
    line_class.define_method("speaker", method!(Line::speaker, 0))?;

    let choice_option_class = module.define_class("ChoiceOption", ruby.class_object())?;
    choice_option_class.undef_default_alloc_func();
    choice_option_class.define_singleton_method("new", method!(choice_option_new, -1))?;
    choice_option_class.define_method("id", method!(ChoiceOption::id, 0))?;
    choice_option_class.define_method("text", method!(ChoiceOption::text, 0))?;
    choice_option_class.define_method("goto", method!(ChoiceOption::goto, 0))?;

    let choice_class = module.define_class("Choice", ruby.class_object())?;
    choice_class.undef_default_alloc_func();
    choice_class.define_singleton_method("new", method!(choice_new, -1))?;
    choice_class.define_method("prompt", method!(Choice::prompt, 0))?;
    choice_class.define_method("options", method!(Choice::options, 0))?;
    choice_class.define_method("option", method!(Choice::option, 1))?;

    let label_class = module.define_class("Label", ruby.class_object())?;
    label_class.undef_default_alloc_func();
    label_class.define_singleton_method("new", method!(label_new, 1))?;
    label_class.define_method("name", method!(Label::name, 0))?;

    let script_class = module.define_class("Script", ruby.class_object())?;
    script_class.undef_default_alloc_func();
    script_class.define_singleton_method("new", method!(script_new, 1))?;
    script_class.define_method("steps", method!(Script::steps, 0))?;
    script_class.define_method("position_for", method!(Script::position_for, 1))?;

    let session_class = module.define_class("Session", ruby.class_object())?;
    session_class.undef_default_alloc_func();
    session_class.define_singleton_method("new", method!(session_new, 1))?;
    session_class.define_method("current", method!(Session::current, 0))?;
    session_class.define_method("finished?", method!(Session::finished, 0))?;
    session_class.define_method("advance", method!(Session::advance, -1))?;

    Ok(())
}
