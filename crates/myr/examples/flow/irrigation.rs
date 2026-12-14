use myr::{
    flow::{Error, Flow, Node, Summary},
    ratatui::style::Color,
    theme::Role,
};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Meter {
    Intake,
    Pump(u8),
    Spring,
    Tank,
    Nursery,
    Mist,
    Standby,
    Orchard,
    Plot(u16),
    Herbs,
    Header,
    Bed,
    Line,
    Drip,
}

pub(super) fn diagram(plots: u16) -> Result<Flow<Meter>, Error> {
    use Meter::*;

    let rate = 8.0 / f64::from(plots);
    let outlets = (1..=plots)
        .map(|n| {
            let label = format!("Plot {n}");
            if n.is_multiple_of(4) {
                Node::new(Plot(n), label, "offline", None).value_role(Role::Warning)
            } else {
                Node::new(Plot(n), label, format!("{rate} L/s"), Some(rate))
            }
        })
        .collect();
    let intake = Node::new(Intake, "Intake", "10.75 L/s", Some(10.75))
        .color(Color::Rgb(62, 172, 208))
        .children(vec![
            Node::new(Pump(1), "East pump", "6.25 L/s", Some(6.25)),
            Node::new(Pump(2), "West pump", "4.5 L/s", Some(4.5)),
        ])
        .split_out(
            Some(8.5),
            vec![
                Node::new(Nursery, "Nursery", "2.25 L/s", Some(2.25))
                    .color(Color::Rgb(227, 165, 69))
                    .children(vec![
                        Node::new(Mist, "Misters", "2.25 L/s", Some(2.25)),
                        Node::new(Standby, "Standby", "0 L/s", Some(0.0)),
                    ]),
            ],
        );
    let mut herbs = Node::new(Drip, "Drip", "2 L/s", Some(2.0));
    for (id, name) in [
        (Line, "Line"),
        (Bed, "Bed"),
        (Header, "Header"),
        (Herbs, "Herbs"),
    ] {
        herbs = Node::new(id, name, "2 L/s", Some(2.0)).children(vec![herbs]);
    }
    Flow::new(
        Summary::new("Irrigation", vec!["Meter readings in L/s".into()])
            .pool_caption("Reservoir", "10 L/s")
            .color(Color::Rgb(77, 130, 215)),
        vec![
            intake,
            Node::new(Spring, "Spring", "1.5 L/s", Some(1.5)),
            Node::new(Tank, "Rain tank", "offline", None).value_role(Role::Warning),
        ],
        vec![
            Node::new(Orchard, "Orchard", "8 L/s", Some(8.0))
                .color(Color::Rgb(85, 192, 135))
                .children(outlets),
            herbs,
        ],
    )
}

pub(super) fn expanded(aligned: bool) -> Result<Flow<Meter>, Error> {
    let mut flow = diagram(1_000)?;
    if aligned {
        flow = flow.align_leaves_to_edges();
    }
    flow.select(&Meter::Drip);
    flow.select(&Meter::Plot(1));
    Ok(flow)
}
