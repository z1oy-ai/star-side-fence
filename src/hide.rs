//! Когда прятать панель.
/// Прямоугольник на экране: лево, верх, право, низ.
pub type Area = [i32; 4];

pub fn covers(window: Area, screen: Area) -> bool {
    window[0] <= screen[0] && window[1] <= screen[1] && window[2] >= screen[2] && window[3] >= screen[3]
}

pub fn overlaps(a: Area, b: Area) -> bool {
    a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3]
}

/// Окно на весь экран. Развёрнутое обычное окно с заголовком — ещё не полный экран.
pub fn fullscreen(window: Option<(Area, bool)>, screen: Area) -> bool {
    window.is_some_and(|(area, titled)| !titled && covers(area, screen))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Area = [0, 0, 1920, 1080];

    #[test]
    fn rules() {
        assert!(fullscreen(Some((SCREEN, false)), SCREEN));
        assert!(!fullscreen(Some(([0, 0, 1920, 1040], true)), SCREEN));
        assert!(overlaps([0, 0, 100, 900], [10, 300, 60, 700]));
        assert!(!overlaps([500, 0, 900, 500], [10, 300, 60, 700]));
    }
}
