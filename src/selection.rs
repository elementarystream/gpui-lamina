//! Which rows of a table are chosen.

use std::ops::Range;

/// The chosen rows of a [`crate::Table`], by their places. The app keeps it and
/// gets the next one from [`crate::Table::on_select_rows`]:
///
/// ```
/// use gpui_lamina::Selection;
///
/// let chosen = Selection::row(2).through(4).toggled(3);
/// assert_eq!(chosen.iter().collect::<Vec<_>>(), [2, 4]);
/// // After the app sorted its rows, from the new places:
/// let moved: Selection = [0, 7].into_iter().collect();
/// assert_eq!(moved.with_cursor(7).cursor(), Some(7));
/// ```
///
/// An app that knows its rows by keys keeps the two ends of a range, too, and
/// gives them back in this order:
///
/// ```
/// use gpui_lamina::Selection;
///
/// let before = Selection::row(2).through(4);
/// assert_eq!((before.anchor(), before.cursor()), (Some(2), Some(4)));
/// let rows: Selection = [2, 3, 4].into_iter().collect();
/// let after = rows.with_cursor(4).with_anchor(2);
/// assert_eq!(after, before);
/// assert_eq!(after.through(3).iter().collect::<Vec<_>>(), [2, 3]);
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    /// In order, none empty, and none touches the next.
    spans: Vec<Range<usize>>,
    /// Where a range begins that Shift makes.
    anchor: Option<usize>,
    /// The row that the arrow keys go on from.
    cursor: Option<usize>,
}

impl Selection {
    /// One row.
    pub fn row(row: usize) -> Self {
        Self::span(row..row.saturating_add(1)).with_cursor(row)
    }

    /// All of so many rows.
    pub fn all(count: usize) -> Self {
        let mut all = Self::span(0..count);
        (all.anchor, all.cursor) = (all.first(), all.last());
        all
    }

    fn span(span: Range<usize>) -> Self {
        Self {
            spans: Vec::from_iter((!span.is_empty()).then_some(span)),
            ..Self::default()
        }
    }

    pub fn contains(&self, row: usize) -> bool {
        let next = self.spans.partition_point(|it| it.end <= row);
        self.spans.get(next).is_some_and(|it| it.contains(&row))
    }

    pub fn is_empty(&self) -> bool {
        self.spans.is_empty()
    }

    /// How many rows are chosen.
    pub fn len(&self) -> usize {
        self.spans.iter().map(ExactSizeIterator::len).sum()
    }

    /// The chosen rows from the first to the last.
    pub fn iter(&self) -> impl Iterator<Item = usize> + '_ {
        self.spans.iter().cloned().flatten()
    }

    /// The row that was pressed last, or that the keys went to. It can be one
    /// that is not chosen. Of rows that the app chose it is the last one.
    pub fn cursor(&self) -> Option<usize> {
        self.cursor
    }

    /// The row where a range begins that Shift makes. The other end is
    /// [`Self::cursor`].
    pub fn anchor(&self) -> Option<usize> {
        self.anchor
    }

    /// Lets the arrow keys, and a range that Shift makes, go on from that row.
    /// It moves the [`Self::anchor`] there, too.
    pub fn with_cursor(mut self, row: usize) -> Self {
        (self.anchor, self.cursor) = (Some(row), Some(row));
        self
    }

    /// Lets a range that Shift makes begin at that row, and leaves the cursor
    /// where it is. The rows between the two are then the range so far, which the
    /// next [`Self::through`] replaces.
    pub fn with_anchor(mut self, row: usize) -> Self {
        self.anchor = Some(row);
        self
    }

    /// With that row chosen if it was not, and not if it was.
    pub fn toggled(mut self, row: usize) -> Self {
        let span = row..row.saturating_add(1);
        match self.contains(row) {
            true => self.remove(span),
            false => self.add(span),
        }
        self.with_cursor(row)
    }

    /// With the rows from where the choice began to that one, in place of those
    /// that it reached before.
    pub fn through(mut self, row: usize) -> Self {
        let anchor = self.anchor.unwrap_or(row);
        let to = |end: usize| anchor.min(end)..anchor.max(end).saturating_add(1);
        if let Some(cursor) = self.cursor {
            self.remove(to(cursor));
        }
        self.add(to(row));
        (self.anchor, self.cursor) = (Some(anchor), Some(row));
        self
    }

    /// With the rows from one to another chosen that were not, and not those that
    /// were.
    pub(crate) fn turned(mut self, from: usize, to: usize) -> Self {
        let span = from.min(to)..from.max(to).saturating_add(1);
        let both = |it: &Range<usize>| it.start.max(span.start)..it.end.min(span.end);
        let had: Vec<_> = self.spans.iter().map(both).collect();
        self.add(span);
        for span in had.into_iter().filter(|it| !it.is_empty()) {
            self.remove(span);
        }
        (self.anchor, self.cursor) = (Some(from), Some(to));
        self
    }

    /// Whether these rows would stay where they are, moved before that one.
    pub(crate) fn is_at(&self, before: usize) -> bool {
        match self.spans.as_slice() {
            [] => true,
            [one] => (one.start..=one.end).contains(&before),
            _ => false,
        }
    }

    /// Without what is beyond so many rows.
    pub(crate) fn within(mut self, count: usize) -> Self {
        self.remove(count..usize::MAX);
        let is_there = |it: Option<usize>| it.is_none_or(|it| it < count);
        if !is_there(self.anchor) || !is_there(self.cursor) {
            (self.anchor, self.cursor) = (self.last(), self.last());
        }
        self
    }

    pub(crate) fn first(&self) -> Option<usize> {
        self.spans.first().map(|it| it.start)
    }

    pub(crate) fn last(&self) -> Option<usize> {
        self.spans.last().map(|it| it.end - 1)
    }

    fn add(&mut self, span: Range<usize>) {
        if span.is_empty() {
            return;
        }
        // Those that it covers or touches become one with it.
        let from = self.spans.partition_point(|it| it.end < span.start);
        let to = self.spans.partition_point(|it| it.start <= span.end);
        let whole = match self.spans.get(from..to) {
            Some([first, .., last]) => first.start.min(span.start)..last.end.max(span.end),
            Some([one]) => one.start.min(span.start)..one.end.max(span.end),
            _ => span,
        };
        self.spans.splice(from..to, [whole]);
    }

    fn remove(&mut self, span: Range<usize>) {
        let from = self.spans.partition_point(|it| it.end <= span.start);
        let to = self.spans.partition_point(|it| it.start < span.end);
        if from >= to {
            return;
        }
        let before = self.spans[from].start..span.start;
        let after = span.end..self.spans[to - 1].end;
        let left = [before, after].into_iter().filter(|it| !it.is_empty());
        self.spans.splice(from..to, left);
    }
}

impl FromIterator<usize> for Selection {
    fn from_iter<T: IntoIterator<Item = usize>>(rows: T) -> Self {
        let mut rows: Vec<_> = rows.into_iter().collect();
        rows.sort_unstable();
        let mut all = Self::default();
        // No list has a row of that number, and none is after it.
        for row in rows.into_iter().filter(|it| *it < usize::MAX) {
            match all.spans.last_mut() {
                Some(last) if row < last.end => {}
                Some(last) if row == last.end => last.end = row + 1,
                _ => all.spans.push(row..row + 1),
            }
        }
        (all.anchor, all.cursor) = (all.last(), all.last());
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(selection: &Selection) -> Vec<usize> {
        selection.iter().collect()
    }

    #[test]
    fn a_range_follows_its_end_and_leaves_the_others() {
        let chosen = Selection::row(8).toggled(3).through(5);
        assert_eq!(rows(&chosen), [3, 4, 5, 8]);
        let chosen = chosen.through(1);
        assert_eq!(rows(&chosen), [1, 2, 3, 8]);
        assert_eq!(chosen.cursor(), Some(1));
        assert_eq!(rows(&Selection::default().through(4)), [4]);
        assert_eq!(rows(&Selection::from_iter([2]).through(4)), [2, 3, 4]);
    }

    #[test]
    fn a_range_goes_on_after_the_app_made_the_choice_anew() {
        let chosen = Selection::row(8).toggled(3).through(5);
        let anew = Selection::from_iter(chosen.iter());
        let anew = anew.with_cursor(5).with_anchor(3);
        assert_eq!(anew, chosen);
        assert_eq!(rows(&anew.through(1)), [1, 2, 3, 8]);
        // One end alone.
        let begun = Selection::default().with_anchor(2);
        assert_eq!((begun.anchor(), begun.cursor()), (Some(2), None));
        assert_eq!(rows(&begun.through(4)), [2, 3, 4]);
        assert_eq!(Selection::row(6).with_anchor(9).within(8).anchor(), Some(6));
    }

    #[test]
    fn a_rectangle_turns_what_it_touches() {
        let chosen = Selection::from_iter([1, 2, 5, 9]);
        let turned = chosen.clone().turned(6, 2);
        assert_eq!(rows(&turned), [1, 3, 4, 6, 9]);
        assert_eq!(turned.cursor(), Some(2));
        assert_eq!(rows(&turned.turned(2, 6)), rows(&chosen));
    }

    #[test]
    fn rows_beside_a_place_are_at_it() {
        let two = Selection::row(3).through(4);
        let at = |place| two.is_at(place);
        assert_eq!([2, 3, 4, 5, 6].map(at), [false, true, true, true, false]);
        assert!(!two.clone().toggled(7).is_at(4));
    }

    #[test]
    fn rows_come_and_go_one_by_one_as_in_a_set() {
        let mut set = std::collections::BTreeSet::new();
        let mut chosen = Selection::default();
        for step in 0..400_usize {
            let row = step * step * 7 % 23;
            if !set.remove(&row) {
                set.insert(row);
            }
            chosen = chosen.toggled(row);
            assert!(chosen.iter().eq(set.iter().copied()), "{chosen:?}");
            assert_eq!(chosen.len(), set.len());
            assert!((0..25).all(|it| chosen.contains(it) == set.contains(&it)));
            assert!(chosen.spans.windows(2).all(|it| it[0].end < it[1].start));
            let same: Selection = set.iter().rev().copied().collect();
            assert_eq!(same.spans, chosen.spans);
        }
    }

    #[test]
    fn what_is_beyond_the_rows_goes() {
        let chosen = Selection::row(2).toggled(6).within(5);
        assert_eq!((rows(&chosen), chosen.cursor()), (vec![2], Some(2)));
        assert_eq!(rows(&Selection::all(9).within(3)), [0, 1, 2]);
        assert!(Selection::all(3).within(0).is_empty());
        assert!(Selection::all(0).is_empty());
        for none in [
            Selection::row(usize::MAX),
            Selection::default().toggled(usize::MAX),
            Selection::from_iter([usize::MAX]),
        ] {
            assert_eq!((none.is_empty(), none.len()), (true, 0));
        }
    }

    #[test]
    fn a_range_goes_on_from_the_last_row_as_in_appkit() {
        let chosen = Selection::from_iter([3, 5]);
        assert_eq!(rows(&chosen.clone().through(6)), [3, 5, 6]);
        let chosen = chosen.through(4).through(3).through(2);
        assert_eq!(rows(&chosen), [2, 3, 4, 5]);
        assert_eq!(rows(&Selection::all(9).through(7)), Vec::from_iter(0..8));
    }
}
