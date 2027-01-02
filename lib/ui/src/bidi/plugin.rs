use super::{
    galley::{Purpose, arrange},
    has_rtl,
};
use egui::{
    Context, Galley, LayerId, Plugin, Shape, Ui,
    epaint::text::LayoutJob,
    layers::{PaintList, ShapeIdx},
};
use std::{collections::HashMap, sync::Arc};

/// Puts the letters of every text in the window where they belong, at the end of each frame.
///
/// That covers whatever egui draws of its own, such as tooltips and buttons. A text stays the
/// same galley from frame to frame, so that it is laid out again only once.
#[derive(Default)]
pub(crate) struct Reordering {
    /// By the address of what egui has laid out, which is kept so that the address stays taken.
    known: HashMap<(usize, Purpose), Entry>,
    /// The addresses of the jobs of what is arranged already.
    arranged: HashMap<usize, Arc<LayoutJob>>,
    frame: u64,
}

struct Entry {
    from: Arc<Galley>,
    to: Arc<Galley>,
    last_used: u64,
}

/// A text that is drawn somewhere.
struct Found {
    layer: LayerId,
    index: ShapeIdx,
    galley: Arc<Galley>,
}

fn address<Value>(value: &Arc<Value>) -> usize {
    Arc::as_ptr(value).addr()
}

fn texts(layer: LayerId, list: &PaintList) -> impl Iterator<Item = Found> + '_ {
    let shapes = list.all_entries().enumerate();
    shapes.filter_map(move |(index, clipped)| match &clipped.shape {
        Shape::Text(text) if has_rtl(text.galley.text()) => Some(Found {
            layer,
            index: ShapeIdx(index),
            galley: Arc::clone(&text.galley),
        }),
        _ => None,
    })
}

impl Reordering {
    /// What takes the place of a galley.
    fn arranged(
        &mut self,
        context: &Context,
        galley: &Arc<Galley>,
        purpose: Purpose,
    ) -> Arc<Galley> {
        if self.arranged.contains_key(&address(&galley.job)) {
            return Arc::clone(galley);
        }
        let frame = self.frame;
        if let Some(entry) = self.known.get_mut(&(address(galley), purpose)) {
            entry.last_used = frame;
            return Arc::clone(&entry.to);
        }
        let arranged = context.fonts_mut(|fonts| arrange(fonts, galley, purpose));
        let to = arranged.map(Arc::new).unwrap_or_else(|| Arc::clone(galley));
        self.arranged.insert(address(&to.job), Arc::clone(&to.job));
        let entry = Entry {
            from: Arc::clone(galley),
            to: Arc::clone(&to),
            last_used: frame,
        };
        self.known.insert((address(&entry.from), purpose), entry);
        to
    }

    /// Forget what was not drawn lately.
    fn clean(&mut self) {
        let frame = self.frame;
        let arranged = &mut self.arranged;
        self.known.retain(|_, entry| {
            let is_used = entry.last_used.saturating_add(1) >= frame;
            if !is_used {
                arranged.remove(&address(&entry.to.job));
            }
            is_used
        });
        self.frame = frame.saturating_add(1);
    }
}

/// Draw another galley in the place of a text.
fn replace(ui: &Ui, text: &Found, galley: Arc<Galley>) {
    let put = |shape: &mut Shape| {
        if let Shape::Text(text) = shape {
            text.galley = galley;
        }
    };
    ui.graphics_mut(|graphics| {
        let list = graphics.entry(text.layer);
        list.mutate_shape(text.index, |clipped| put(&mut clipped.shape));
    });
}

impl Plugin for Reordering {
    fn debug_name(&self) -> &'static str {
        "the order of letters"
    }

    fn on_end_pass(&mut self, ui: &mut Ui) {
        let layers = ui.memory(|memory| memory.layer_ids().collect::<Vec<_>>());
        let layers = [LayerId::background(), LayerId::debug()]
            .into_iter()
            .chain(layers);
        let found: Vec<Found> = ui.graphics(|graphics| {
            let lists = layers.filter_map(|layer| Some((layer, graphics.get(layer)?)));
            lists.flat_map(|(layer, list)| texts(layer, list)).collect()
        });
        for text in found {
            let arranged = self.arranged(ui.ctx(), &text.galley, Purpose::Drawing);
            replace(ui, &text, arranged);
        }
        self.clean();
    }
}

/// Lay out a text for something that has to know where its letters are.
pub(crate) fn lay_out(ui: &Ui, job: LayoutJob) -> Arc<Galley> {
    let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
    if !has_rtl(galley.text()) {
        return galley;
    }
    let plugin = ui.ctx().plugin_or_default::<Reordering>();
    plugin.lock().arranged(ui.ctx(), &galley, Purpose::Editing)
}
