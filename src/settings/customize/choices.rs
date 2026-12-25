//! Orden y visibilidad elegidos por el usuario.

/// Algo que se puede mostrar, ocultar y cambiar de sitio.
pub trait Item: Copy + PartialEq + 'static {
    const ALL: &'static [Self];

    /// Nombre con el que se guarda. No debe cambiar entre versiones.
    fn id(self) -> &'static str;
    fn label(self) -> &'static str;

    fn visible_by_default(self) -> bool {
        true
    }

    /// Si no se puede ocultar.
    fn required(self) -> bool {
        false
    }
}

/// Elementos en el orden elegido, y si cada uno se ve.
#[derive(Debug, Clone, PartialEq)]
pub struct Choices<T>(pub(super) Vec<(T, bool)>);

impl<T: Item> Default for Choices<T> {
    fn default() -> Self {
        let all = T::ALL.iter();
        Self(all.map(|item| (*item, item.visible_by_default())).collect())
    }
}

impl<T: Item> Choices<T> {
    pub fn all(&self) -> &[(T, bool)] {
        &self.0
    }

    pub fn visible(&self) -> Vec<T> {
        let visible = self.0.iter().filter(|(_, visible)| *visible);
        visible.map(|(item, _)| *item).collect()
    }

    /// Devuelve `false` si ese elemento no se puede ocultar.
    pub fn toggle(&mut self, index: usize) -> bool {
        let last = self.visible().len() == 1;
        let Some((item, visible)) = self.0.get_mut(index) else {
            return false;
        };
        if *visible && (last || item.required()) {
            return false;
        }
        *visible = !*visible;
        true
    }

    /// Lo mueve un puesto y devuelve dónde quedó.
    pub fn shift(&mut self, index: usize, forward: bool) -> usize {
        let target = if forward {
            index + 1
        } else {
            index.saturating_sub(1)
        };
        if index.max(target) >= self.0.len() {
            return index;
        }
        self.0.swap(index, target);
        target
    }

    /// Vacío si no se cambió nada: así, lo que traiga una versión nueva aparece en su sitio.
    pub(super) fn save(&self) -> Vec<(String, bool)> {
        if *self == Self::default() {
            return Vec::new();
        }
        let all = self.0.iter();
        all.map(|(item, visible)| (item.id().into(), *visible))
            .collect()
    }

    /// Ignora lo que no conoce. Lo que falte, como algo de una versión posterior, se pone detrás de lo
    /// que lo precede de fábrica.
    pub(super) fn load(saved: &[(String, bool)]) -> Self {
        let mut choices: Vec<(T, bool)> = Vec::new();
        for (id, visible) in saved {
            let item = T::ALL.iter().find(|item| item.id() == id);
            if let Some(item) = item
                && choices.iter().all(|(other, _)| other != item)
            {
                choices.push((*item, *visible || item.required()));
            }
        }
        let mut previous = None;
        for (item, visible) in Self::default().0 {
            let find = |wanted: T| choices.iter().position(|(other, _)| *other == wanted);
            if find(item).is_none() {
                let place = previous
                    .and_then(find)
                    .map_or(choices.len(), |index| index + 1);
                choices.insert(place, (item, visible));
            }
            previous = Some(item);
        }
        if choices.iter().any(|(_, visible)| *visible) {
            Self(choices)
        } else {
            Self::default()
        }
    }
}
