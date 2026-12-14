use embassy_time::Duration;

use embassy_embedded_hal::shared_bus::{asynch::i2c, blocking::i2c::I2cDevice};
use embassy_rp::{
    Peripherals, gpio::{Input, Level, Pull}, i2c::{Blocking, I2c, Instance}, peripherals::I2C0, adc
};

use embassy_rp::adc::{Adc, Channel, Config};

use crate::{
    debounce::DebouncedInput, guitar::{ButtonState, GuitarState, StrumState}, i2c_helpers::I2cBlocking,
};

static GP_STRUM_U: u8 = 16;
static GP_STRUM_D: u8 = 17;

static GP_START: u8 = 13;
static GP_SELECT: u8 = 14;

static GP_STICK_R: u8 = 6;
static GP_STICK_L: u8 = 7;
static GP_STICK_U: u8 = 9;
static GP_STICK_D: u8 = 8;

static GP_FRET_1: u8 = 18;
static GP_FRET_2: u8 = 19;
static GP_FRET_3: u8 = 20;
static GP_FRET_4: u8 = 21;
static GP_FRET_5: u8 = 22;

pub struct WiredWtIn<'d> {
    fret_1: Option<DebouncedInput<'d>>,
    fret_2: Option<DebouncedInput<'d>>,
    fret_3: Option<DebouncedInput<'d>>,
    fret_4: Option<DebouncedInput<'d>>,
    fret_5: Option<DebouncedInput<'d>>,

    start: Option<DebouncedInput<'d>>,
    select: Option<DebouncedInput<'d>>,

    strum_up: Option<DebouncedInput<'d>>,
    strum_down: Option<DebouncedInput<'d>>,

    tilt: Option<MPU6050>,
    smooth_tilt: i16,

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

pub struct MPU6050
{
    interface: I2cBlocking
}


impl MPU6050 {
    
    pub fn new(mut i2c: I2cBlocking) -> Self
    {
        i2c.write(0x68u16, &[0x6Bu8, 0x00u8]);
        Self { interface: i2c }
    }

    pub fn read_accel_x(&mut self) -> i16
    {
        let mut read = [0x00u8; 2];
        self.interface.write_read(0x68u16, &[0x3B], &mut read);
        i16::from_be_bytes(read)
    }

    pub fn read_accel_y(&mut self) -> i16
    {
        let mut read = [0x00u8; 2];
        self.interface.write_read(0x68u16, &[0x3D], &mut read);
        i16::from_be_bytes(read)
    }

    pub fn read_accel_z(&mut self) -> i16
    {
        let mut read = [0x00u8; 2];
        self.interface.write_read(0x68u16, &[0x3F], &mut read);
        i16::from_be_bytes(read)
    }
}

impl<'d> WiredWtIn<'d> {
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

        dpad_u: Option<Input<'d>>,
        dpad_r: Option<Input<'d>>,
        dpad_d: Option<Input<'d>>,
        dpad_l: Option<Input<'d>>,

        mut tilt: Option<MPU6050>,

        mut whammy: Option<(Channel<'d>, Adc<'d, adc::Blocking>)>,

    ) -> Self {

        let debounce = Duration::from_millis(50);
        WiredWtIn {
            fret_1: fret_1.map(|i| {DebouncedInput::new(i, debounce)}),
            fret_2: fret_2.map(|i| {DebouncedInput::new(i, debounce)}),
            fret_3: fret_3.map(|i| {DebouncedInput::new(i, debounce)}),
            fret_4: fret_4.map(|i| {DebouncedInput::new(i, debounce)}),
            fret_5: fret_5.map(|i| {DebouncedInput::new(i, debounce)}),

            start: start.map(|i| {DebouncedInput::new(i, debounce)}),
            select: select.map(|i| {DebouncedInput::new(i, debounce)}),

            strum_up: strum_up.map(|i| {DebouncedInput::new(i, debounce)}),
            strum_down: strum_down.map(|i| {DebouncedInput::new(i, debounce)}),

            tilt: tilt,
            smooth_tilt: 0,
            whammy: whammy,
        }
    }

    pub fn get_state(&mut self) -> GuitarState {

        let tilt = match self.tilt.as_mut() {
            Some(mpu6050) => mpu6050.read_accel_x(),
            None => 0,
        };

        self.smooth_tilt = ((self.smooth_tilt as f32 * 0.95) + tilt as f32 * 0.05) as i16;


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
            tilt: self.smooth_tilt,
            dpad: Default::default(),
        }
    }
}
