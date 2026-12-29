use super::{Application, Event, FrameStats, dispatch};
use crate::perf::{Frame, InputKind, Metrics, Observer, Sample};
use std::{
    io::{self, Write},
    time::{Duration, Instant},
};

enum Format {
    Text,
    Json,
}

#[derive(Default)]
struct Inputs {
    first: Option<Instant>,
    count: usize,
}

#[derive(Default)]
pub(super) struct Recorder {
    report: Option<(Format, Box<Metrics>)>,
    pending: Inputs,
    // Background output can still be flushing while further events arrive.
    in_flight: Option<(Duration, Inputs)>,
}

impl Recorder {
    pub(super) fn from_env() -> Self {
        let format = match std::env::var("MYR_PERF").as_deref() {
            Ok("1") => Format::Text,
            Ok("json") => Format::Json,
            _ => return Self::default(),
        };
        Self {
            report: Some((format, Box::default())),
            ..Self::default()
        }
    }

    pub(super) fn enabled(&self, app: &mut impl Application) -> bool {
        self.report.is_some() || app.perf_observer().is_some()
    }

    fn observe(&mut self, app: &mut impl Application, sample: Sample) {
        if let Some((_, metrics)) = &mut self.report {
            metrics.observe(sample);
        }
        if let Some(observer) = app.perf_observer() {
            observer.observe(sample);
        }
    }

    pub(super) fn dispatch(&mut self, app: &mut impl Application, event: Event) -> bool {
        let resize = matches!(event, Event::Resize(..));
        if !self.enabled(app) {
            return dispatch(app, event) || resize;
        }
        let kind = match &event {
            Event::Key(_) => InputKind::Key,
            Event::Mouse(_) => InputKind::Mouse,
            Event::Paste(_) => InputKind::Paste,
            Event::Resize(..) => InputKind::Resize,
            Event::FocusGained | Event::FocusLost => InputKind::Focus,
        };
        let start = Instant::now();
        let redraw = dispatch(app, event) || resize;
        let elapsed = start.elapsed();
        if redraw && matches!(kind, InputKind::Key | InputKind::Mouse | InputKind::Paste) {
            self.pending.first.get_or_insert(start);
            self.pending.count += 1;
        }
        self.observe(
            app,
            Sample::Dispatch {
                kind,
                elapsed,
                redraw,
            },
        );
        redraw
    }

    pub(super) fn tick<A: Application>(
        &mut self,
        app: &mut A,
        tick: impl FnOnce(&mut A, Instant) -> bool,
    ) -> bool {
        let measuring = self.enabled(app);
        let now = Instant::now();
        let redraw = tick(app, now);
        if measuring {
            self.observe(
                app,
                Sample::Tick {
                    elapsed: now.elapsed(),
                    redraw,
                },
            );
        }
        redraw
    }

    pub(super) fn drawn(&mut self, draw: Option<Duration>) {
        let inputs = std::mem::take(&mut self.pending);
        self.in_flight = draw.map(|elapsed| (elapsed, inputs));
    }

    pub(super) fn presented(&mut self, app: &mut impl Application, stats: FrameStats) {
        if let Some((draw, inputs)) = self.in_flight.take() {
            self.observe(
                app,
                Sample::Frame(Frame {
                    stats,
                    draw,
                    inputs: inputs.count,
                    input_to_flush: inputs
                        .first
                        .map(|first| stats.finished.duration_since(first)),
                }),
            );
        }
        app.frame_presented(stats);
    }

    pub(super) fn report(self) {
        if let Some((format, metrics)) = self.report {
            let mut out = io::stderr().lock();
            let _ = match format {
                Format::Text => writeln!(out, "{metrics}"),
                Format::Json => writeln!(out, "{}", metrics.json()),
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::Frame as Canvas;

    #[derive(Default)]
    struct App {
        metrics: Option<Metrics>,
        callbacks: usize,
    }

    impl Application for App {
        fn draw(&mut self, _: &mut Canvas) {}
        fn event(&mut self, event: Event) -> bool {
            matches!(event, Event::Paste(_))
        }
        fn finished(&self) -> bool {
            false
        }
        fn perf_observer(&mut self) -> Option<&mut dyn Observer> {
            self.metrics.as_mut().map(|m| m as &mut dyn Observer)
        }
        fn frame_presented(&mut self, _: FrameStats) {
            self.callbacks += 1;
        }
    }

    fn frame() -> FrameStats {
        let started = Instant::now();
        FrameStats {
            started,
            finished: started + Duration::from_millis(7),
            graphics_bytes: 37,
        }
    }

    #[test]
    fn input_during_output_belongs_to_the_following_frame() {
        let mut recorder = Recorder::default();
        let mut app = App {
            metrics: Some(Metrics::default()),
            ..App::default()
        };
        assert!(!recorder.dispatch(&mut app, Event::FocusGained));
        assert!(recorder.dispatch(&mut app, Event::Resize(40, 20)));
        assert!(recorder.tick(&mut app, |_, _| true));
        recorder.drawn(Some(Duration::from_millis(2)));
        assert!(recorder.dispatch(&mut app, Event::Paste("one".into())));
        let first = recorder.pending.first.unwrap();
        assert!(recorder.dispatch(&mut app, Event::Paste("two".into())));
        recorder.presented(&mut app, frame());
        assert_eq!(app.metrics.as_ref().unwrap().input_frames, 0);
        let stats = frame();
        recorder.drawn(Some(Duration::from_millis(3)));
        recorder.presented(&mut app, stats);
        let metrics = app.metrics.unwrap();
        assert_eq!(app.callbacks, 2);
        assert_eq!(metrics.frames, 2);
        assert_eq!(metrics.flush_gap.samples().len(), 1);
        assert_eq!(metrics.graphics_bytes, 74);
        assert_eq!(metrics.events, 4);
        assert_eq!(metrics.event_redraws, 3);
        assert_eq!(metrics.tick_redraws, 1);
        assert_eq!(metrics.input_frames, 1);
        assert_eq!(metrics.presented_inputs, 2);
        assert_eq!(
            metrics.input_to_flush.samples().next(),
            Some(stats.finished - first)
        );
        assert_eq!(
            metrics.frame.summary().unwrap().max,
            Duration::from_millis(7)
        );
        assert_eq!(
            metrics.output.summary().unwrap().max,
            Duration::from_millis(5)
        );
    }

    #[test]
    fn opting_out_preserves_resize_and_frame_callbacks_and_clears_pending_input() {
        let mut recorder = Recorder::default();
        let mut app = App::default();
        assert!(!recorder.enabled(&mut app));
        assert!(recorder.dispatch(&mut app, Event::Resize(80, 24)));
        assert!(!recorder.tick(&mut app, |_, _| false));
        app.metrics = Some(Metrics::default());
        assert!(recorder.dispatch(&mut app, Event::Paste("anything".into())));
        app.metrics = None;
        recorder.drawn(None);
        recorder.presented(&mut app, frame());
        app.metrics = Some(Metrics::default());
        recorder.drawn(Some(Duration::ZERO));
        recorder.presented(&mut app, frame());
        assert_eq!(app.callbacks, 2);
        assert_eq!(app.metrics.unwrap().input_frames, 0);
    }
}
