use super::*;
use splice::quote;
use std::collections::BTreeSet;

pub(super) const HEADER: &str = "// Active configuration. Edit values directly; only changed settings become user overrides.\n// Remove a setting to restore inheritance. Unchanged values and layouts stay inherited.\n// Invalid saves stay here. Reopen the same edit command to recover this draft.\n\n";
pub(super) fn clean(text: &str) -> String {
    let mut body = text.strip_prefix(HEADER).unwrap_or(text);
    while body.starts_with("// config-error: ") {
        body = body.split_once('\n').map_or("", |(_, rest)| rest);
    }
    body.to_owned()
}

pub(super) fn patch_options(patch: &PanePatch) -> Options {
    let mut result = patch.widget.fields().cloned().unwrap_or_default();
    if let Some(title) = &patch.title {
        result.insert("title".into(), title.value.clone().into());
    }
    if let Some(border) = &patch.border {
        result.insert("border".into(), border.value.into());
    }
    let mut floating = std::collections::BTreeMap::new();
    if let Some(position) = &patch.floating.position {
        floating.insert("position", position_name(position.value).into());
    }
    if let Some(width) = &patch.floating.width {
        floating.insert("width", number(width.value));
    }
    if let Some(height) = &patch.floating.height {
        floating.insert("height", number(height.value));
    }
    if !floating.is_empty() {
        result.insert("floating".into(), Options::object(floating));
    }
    Options::object(result)
}
fn number(value: u16) -> Options {
    Options::new(Value::Number(value.to_string()))
}
fn position_name(value: FloatingPosition) -> &'static str {
    match value {
        FloatingPosition::Center => "center",
        FloatingPosition::Bottom => "bottom",
        FloatingPosition::Fill => "fill",
    }
}
fn pane_options(
    app: &ApplicationDefinition,
    user: &Overrides,
    name: &str,
    screen: Option<&str>,
) -> Result<Options, Error> {
    let pane = app
        .panes
        .get(name)
        .ok_or_else(|| Error::new(&Source::rust(name), "Unknown pane"))?;
    let floating = FloatingSettings::default();
    let mut options = Options::object([
        ("title", Options::from(name)),
        ("border", true.into()),
        (
            "floating",
            Options::object([
                ("position", position_name(floating.position.value).into()),
                ("width", number(floating.width.value)),
                ("height", number(floating.height.value)),
            ]),
        ),
    ]);
    options.overlay(&pane.widget.defaults, Layer::ApplicationPane);
    options.overlay(&patch_options(&pane.defaults), Layer::ApplicationPane);
    let screen_definition =
        screen.and_then(|name| app.screens.iter().find(|s| s.name.value == name));
    if let Some(patch) = screen_definition.and_then(|s| s.settings.panes.get(name)) {
        options.overlay(&patch_options(patch), Layer::ApplicationScreen);
    }
    if let Some(patch) = user
        .panes
        .get(name)
        .filter(|_| screen_definition.is_none_or(|s| s.customizable))
    {
        options.overlay(&patch_options(&patch.value), Layer::UserPane);
    }
    if let Some(patch) = screen
        .and_then(|screen| user.screens.iter().find(|s| s.name.value == screen))
        .and_then(|s| s.settings.panes.get(name))
    {
        options.overlay(&patch_options(patch), Layer::UserScreen);
    }
    Ok(options)
}
fn condition(value: &Condition) -> String {
    match value {
        Condition::Compare(d, c, n) => format!(
            "{} {} {n}",
            match d {
                Dimension::Cols => "cols",
                Dimension::Rows => "rows",
            },
            match c {
                Comparison::Less => "<",
                Comparison::LessEqual => "<=",
                Comparison::Greater => ">",
                Comparison::GreaterEqual => ">=",
            }
        ),
        Condition::And(a, b) => format!("({} && {})", condition(a), condition(b)),
        Condition::Or(a, b) => format!("({} || {})", condition(a), condition(b)),
    }
}
fn grid(grid: &GridSpec) -> String {
    format!(
        "[\n{}{}\n]",
        grid.sizing
            .as_ref()
            .map(|s| format!(
                "  {}\n",
                pretty(&sizing_options(&s.value), 0).replace('\n', "\n  ")
            ))
            .unwrap_or_default(),
        grid.cells
            .iter()
            .map(|row| format!(
                "  {}",
                row.iter()
                    .map(|n| if n.value == "empty" {
                        "empty".into()
                    } else {
                        quote(&n.value)
                    })
                    .collect::<Vec<_>>()
                    .join(" ")
            ))
            .collect::<Vec<_>>()
            .join("\n")
    )
}
fn sizing_options(sizing: &GridSizing) -> Options {
    let mut fields = std::collections::BTreeMap::new();
    for (name, tracks) in [("columns", &sizing.columns), ("rows", &sizing.rows)] {
        if let Some(tracks) = tracks {
            fields.insert(
                name,
                Options::new(Value::Array(
                    tracks
                        .value
                        .iter()
                        .map(|t| match t.value {
                            Track::Fixed(n) => number(n),
                            Track::Flex(n) => Options::from(format!("{n}fr")),
                        })
                        .collect(),
                )),
            );
        }
    }
    for (name, gap) in [
        ("columnGap", &sizing.column_gap),
        ("rowGap", &sizing.row_gap),
    ] {
        if let Some(gap) = gap {
            fields.insert(name, number(gap.value));
        }
    }
    Options::object(fields)
}
pub(super) fn layout(layout: &LayoutSpec) -> String {
    let mut text = grid(&layout.default.value);
    for (c, g) in &layout.variants {
        text.push_str(&format!("\n{} {}", condition(&c.value), grid(&g.value)));
    }
    text
}
fn screen_options(
    app: &ApplicationDefinition,
    user: &Overrides,
    name: &str,
) -> Result<Options, Error> {
    let screen = app.screens.iter().find(|s| s.name.value == name);
    let title = screen
        .and_then(|s| s.settings.title.as_ref())
        .map_or(name.to_owned(), |t| t.value.clone());
    let mut names = BTreeSet::new();
    if let Some(screen) = screen {
        names.extend(screen.settings.panes.keys().cloned());
        for grid in std::iter::once(&screen.layout.default)
            .chain(screen.layout.variants.iter().map(|(_, g)| g))
        {
            names.extend(
                grid.value
                    .cells
                    .iter()
                    .flatten()
                    .filter(|n| n.value != "empty")
                    .map(|n| n.value.clone()),
            );
        }
    }
    if let Some(screen) = user.screens.iter().find(|s| s.name.value == name) {
        names.extend(screen.settings.panes.keys().cloned());
        if let Some(layout) = &screen.layout {
            for grid in
                std::iter::once(&layout.default).chain(layout.variants.iter().map(|(_, g)| g))
            {
                names.extend(
                    grid.value
                        .cells
                        .iter()
                        .flatten()
                        .filter(|n| n.value != "empty")
                        .map(|n| n.value.clone()),
                );
            }
        }
    }
    let mut floating = Options::array([]);
    for (settings, layer) in [
        (screen.map(|s| &s.settings), Layer::ApplicationScreen),
        (
            user.screens
                .iter()
                .find(|s| s.name.value == name)
                .map(|s| &s.settings),
            Layer::UserScreen,
        ),
    ] {
        if let Some(value) = settings.and_then(|s| s.floating.as_ref()) {
            floating = Options::array(value.value.iter().map(|name| {
                let mut item = Options::from(name.value.clone()).at(name.source.clone());
                item.layer = layer;
                item
            }))
            .at(value.source.clone());
            floating.layer = layer;
        }
    }
    names.extend(floating.strings()?.value);
    let panes = names
        .into_iter()
        .map(|p| pane_options(app, user, &p, Some(name)).map(|options| (p, options)))
        .collect::<Result<Vec<_>, _>>()?;
    let mut title = Options::from(title);
    title.layer = if screen.and_then(|s| s.settings.title.as_ref()).is_some() {
        Layer::ApplicationScreen
    } else {
        Layer::Framework
    };
    if let Some(value) = user
        .screens
        .iter()
        .find(|s| s.name.value == name)
        .and_then(|s| s.settings.title.as_ref())
    {
        title = Options::from(value.value.clone());
        title.layer = Layer::UserScreen;
    }
    Ok(Options::object([
        ("title", title),
        ("floating", floating),
        ("panes", Options::object(panes)),
    ]))
}
pub(super) fn options(
    app: &ApplicationDefinition,
    user: &Overrides,
    scope: &EditScope,
) -> Result<Options, Error> {
    match scope {
        EditScope::Application => Ok(myr_layout::resolve_with_settings(
            &app.panes.model()?,
            &app.screens,
            &app.settings.defaults,
            user,
        )?
        .app()
        .options()),
        EditScope::Pane(name) => pane_options(app, user, name, None),
        EditScope::Screen(name) => screen_options(app, user, name),
        EditScope::ScreenPane { screen, pane } => Ok(Options::object([(
            "panes",
            Options::object([(pane.clone(), pane_options(app, user, pane, Some(screen))?)]),
        )])),
        EditScope::File => unreachable!(),
    }
}

pub(super) fn pretty(value: &Options, indent: usize) -> String {
    let (open, close, values) = match &value.value {
        Value::Object(fields) if !fields.is_empty() => (
            '{',
            '}',
            fields
                .iter()
                .map(|(key, value)| format!("{}: {}", quote(key), pretty(value, indent + 2)))
                .collect::<Vec<_>>(),
        ),
        Value::Array(values) if !values.is_empty() => (
            '[',
            ']',
            values
                .iter()
                .map(|value| pretty(value, indent + 2))
                .collect(),
        ),
        _ => return value.to_json5(),
    };
    format!(
        "{open}\n{}\n{}{close}",
        values
            .iter()
            .map(|v| format!("{}{v},", " ".repeat(indent + 2)))
            .collect::<Vec<_>>()
            .join("\n"),
        " ".repeat(indent)
    )
}

pub(super) fn effective_layout<'a>(
    app: &'a ApplicationDefinition,
    user: &'a Overrides,
    name: &str,
) -> Option<&'a LayoutSpec> {
    user.screens
        .iter()
        .find(|s| s.name.value == name)
        .and_then(|s| s.layout.as_ref())
        .or_else(|| {
            app.screens
                .iter()
                .find(|s| s.name.value == name)
                .map(|s| &s.layout)
        })
}

pub(super) fn render(
    app: &ApplicationDefinition,
    user: &Document,
    scope: &EditScope,
    context: Option<&str>,
) -> Result<String, Error> {
    app.resolve(&user.overrides)?;
    let mut scopes = match scope {
        EditScope::File => std::iter::once(EditScope::Application)
            .chain(
                app.panes
                    .iter()
                    .map(|p| EditScope::Pane(p.name.value.clone()))
                    .chain(
                        app.screens
                            .iter()
                            .map(|s| EditScope::Screen(s.name.value.clone())),
                    ),
            )
            .collect::<Vec<_>>(),
        _ => vec![scope.clone()],
    };
    if scope == &EditScope::File {
        for screen in &user.overrides.screens {
            let scope = EditScope::Screen(screen.name.value.clone());
            if !scopes.contains(&scope) {
                scopes.push(scope);
            }
        }
    }
    let mut body = String::from(HEADER);
    if let (EditScope::Pane(_), Some(screen)) = (scope, context) {
        body.push_str(&format!("// These are pane defaults across screens. Use :editScreenPaneConfig for overrides on {}.\n\n", quote(screen)));
    }
    for scope in scopes {
        if let EditScope::Screen(name) | EditScope::ScreenPane { screen: name, .. } = &scope
            && effective_layout(app, &user.overrides, name).is_none()
        {
            return Err(Error::new(&Source::rust(name), "Unknown screen"));
        }
        body.push_str(&format!(
            "{} {}",
            splice::heading(&scope),
            pretty(&options(app, &user.overrides, &scope)?, 0)
        ));
        if let EditScope::Screen(name) = &scope {
            body.push(' ');
            body.push_str(&layout(
                effective_layout(app, &user.overrides, name).unwrap(),
            ));
        }
        body.push_str("\n\n");
    }
    Ok(body)
}
