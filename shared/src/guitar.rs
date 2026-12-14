#[derive(PartialEq)]
pub enum ButtonState {
    Pressed,
    Released,
}

#[derive(PartialEq)]
pub enum DpadState {
    Up,
    UpRight,
    Right,
    DownRight,
    Down,
    DownLeft,
    Left,
    UpLeft,
    Neutral,
}

#[derive(PartialEq)]
pub enum StrumState {
    Up,
    Down,
    Neutral,
}

#[derive(PartialEq)]
pub struct TapBarState {
    // No idea how to represent this so it's blank for now
}

pub struct GuitarState {
    pub upper_frets: [ButtonState; 6],
    pub lower_frets: [ButtonState; 6],
    pub tap_bar: TapBarState,

    pub tilt: i16,
    pub whammy: u16,

    pub start: ButtonState,
    pub select: ButtonState,
    pub home: ButtonState,

    pub dpad: DpadState,
    pub strum: StrumState,
}

impl Default for ButtonState {
    fn default() -> Self {
        ButtonState::Released
    }
}

impl Default for TapBarState {
    fn default() -> Self {
        Self {}
    }
}

impl Default for StrumState {
    fn default() -> Self {
        StrumState::Neutral
    }
}

impl Default for DpadState {
    fn default() -> Self {
        DpadState::Neutral
    }
}

impl Default for GuitarState {
    fn default() -> Self {
        Self {
            upper_frets: Default::default(),
            lower_frets: Default::default(),
            tap_bar: Default::default(),
            tilt: Default::default(),
            whammy: Default::default(),
            start: Default::default(),
            select: Default::default(),
            home: Default::default(),
            dpad: Default::default(),
            strum: Default::default(),
        }
    }
}