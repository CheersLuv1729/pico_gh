use embassy_time::Duration;

use embassy_embedded_hal::shared_bus::{asynch::i2c, blocking::i2c::I2cDevice};
use embassy_rp::{
    Peripherals, gpio::{Input, Level, Pull}, i2c::{Blocking, I2c, Instance}, peripherals::I2C0, adc
};

use embassy_rp::adc::{Adc, Channel, Config};

use crate::{
    debounce::DebouncedInput, guitar::{ButtonState, GuitarState, StrumState}, i2c_helpers::I2cBlocking,
};

pub static GP_STRUM_U: u8 = 6;
pub static GP_STRUM_D: u8 = 7;

pub static GP_TILT: u8 = 8;

pub static GP_START: u8 = 0;
pub static GP_SELECT: u8 = 1;

pub static GP_ADC_WHAMMY: u8 = 28;

pub static GP_FRET_1: u8 = 20;
pub static GP_FRET_2: u8 = 19;
pub static GP_FRET_3: u8 = 18;
pub static GP_FRET_4: u8 = 17;
pub static GP_FRET_5: u8 = 16;

pub struct WiredKramerIn<'d> {
    fret_1: Option<DebouncedInput<'d>>,
    fret_2: Option<DebouncedInput<'d>>,
    fret_3: Option<DebouncedInput<'d>>,
    fret_4: Option<DebouncedInput<'d>>,
    fret_5: Option<DebouncedInput<'d>>,

    start: Option<DebouncedInput<'d>>,
    select: Option<DebouncedInput<'d>>,

    strum_up: Option<DebouncedInput<'d>>,
    strum_down: Option<DebouncedInput<'d>>,

    tilt: Option<DebouncedInput<'d>>,

    whammy: Option<(Channel<'d>, Adc<'d, adc::Blocking>)>,
}

fn gpio_to_button(gpio: &mut Option<DebouncedInput<>>) -> ButtonState {
    match gpio {
        Some(gpio) => match gpio.is_low() {
            true => ButtonState::Pressed,
            false => ButtonState::Released,
        },
        None => ButtonState::Released,
    }
}


impl<'d> WiredKramerIn<'d> {
    pub fn new(
        fret_1: Option<Input<'d>>,
        fret_2: Option<Input<'d>>,
        fret_3: Option<Input<'d>>,
        fret_4: Option<Input<'d>>,
        fret_5: Option<Input<'d>>,

        start: Option<Input<'d>>,
        select: Option<Input<'d>>,

        strum_up: Option<Input<'d>>,
        strum_down: Option<Input<'d>>,

        tilt: Option<Input<'d>>,

        mut whammy: Option<(Channel<'d>, Adc<'d, adc::Blocking>)>,

    ) -> Self {

        let debounce = Duration::from_millis(50);
        WiredKramerIn {
            fret_1: fret_1.map(|i| {DebouncedInput::new(i, debounce)}),
            fret_2: fret_2.map(|i| {DebouncedInput::new(i, debounce)}),
            fret_3: fret_3.map(|i| {DebouncedInput::new(i, debounce)}),
            fret_4: fret_4.map(|i| {DebouncedInput::new(i, debounce)}),
            fret_5: fret_5.map(|i| {DebouncedInput::new(i, debounce)}),

            start: start.map(|i| {DebouncedInput::new(i, debounce)}),
            select: select.map(|i| {DebouncedInput::new(i, debounce)}),

            strum_up: strum_up.map(|i| {DebouncedInput::new(i, debounce)}),
            strum_down: strum_down.map(|i| {DebouncedInput::new(i, debounce)}),

            tilt: tilt.map(|i| {DebouncedInput::new(i, debounce)}),

            whammy: whammy,
        }
    }

    pub fn get_state(&mut self) -> GuitarState {

        GuitarState {
            upper_frets: [
                gpio_to_button(&mut self.fret_1),
                gpio_to_button(&mut self.fret_2),
                gpio_to_button(&mut self.fret_3),
                gpio_to_button(&mut self.fret_4),
                gpio_to_button(&mut self.fret_5),
                ButtonState::Released,
            ],

            select: gpio_to_button(&mut self.select),
            start: gpio_to_button(&mut self.start),

            strum: match (
                gpio_to_button(&mut self.strum_up),
                gpio_to_button(&mut self.strum_down),
            ) {
                (ButtonState::Pressed, ButtonState::Released) => StrumState::Up,
                (ButtonState::Released, ButtonState::Pressed) => StrumState::Down,
                _ => StrumState::Neutral,
            },

            home: match (gpio_to_button(&mut self.select), gpio_to_button(&mut self.start)) {
                (ButtonState::Pressed, ButtonState::Pressed) => ButtonState::Pressed,
                _ => ButtonState::Released,
            },

            whammy: match &mut self.whammy
            {
                Some((input, adc)) => {
                    match adc.blocking_read(input)
                    {
                        //  ADC ON RPi is 12 bits so we shift it over
                        Ok(v) => v << 4,
                        Err(_) => 0x00,
                    }
                },
                None => 0x00,
            },

            lower_frets: Default::default(),
            tap_bar: Default::default(),
            tilt: match &mut self.tilt {
                Some(state) => {
                    if state.is_high()
                    {
                        16384
                    }
                    else {
                        -16384
                    }
                },
                None => 0,
            },
            dpad: Default::default(),
        }
    }
}
