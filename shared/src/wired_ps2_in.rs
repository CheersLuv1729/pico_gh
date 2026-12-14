use embassy_time::{Duration, Instant, Timer, block_for};

use embassy_embedded_hal::shared_bus::{asynch::i2c, blocking::i2c::I2cDevice};
use embassy_rp::{
    Peripherals, adc, gpio::{Input, Level, Output, Pull}, peripherals::SPI0, spi::{Blocking, Spi}
};


use embassy_rp::adc::{Adc, Channel, Config};
use embedded_hal_1::spi::SpiBus;

use crate::{
    debounce::DebouncedInput, guitar::{ButtonState::{self, Pressed, Released}, GuitarState, StrumState}, i2c_helpers::I2cBlocking,
};

static GP_MISO: u8 = 16;
static GP_MOSI: u8 = 17;
static GP_CLK: u8 = 13;
static GP_AT: u8 = 14;
pub struct WiredPs2In<'d> {
    spi: Spi<'d, SPI0, Blocking>,
    cs: Output<'d>,
    ack: Input<'d>,
    
}

fn send_data(spi: &mut Spi<'_, SPI0, Blocking>, cs: &mut Output, data: &[u8], ack: &mut Input)
{

    cs.set_high();
    block_for(Duration::from_micros(30));
    cs.set_low();
    block_for(Duration::from_micros(15));
    for d in data
    {
        spi.blocking_write(&[*d]);
        ack.wait_for_low();
    }
    block_for(Duration::from_micros(15));
    cs.set_high();
    block_for(Duration::from_micros(250));
}

fn tx_data_in_place(spi: &mut Spi<'_, SPI0, Blocking>, cs: &mut Output, data: &mut [u8], ack: &mut Input)
{
    cs.set_high();
    block_for(Duration::from_micros(30));
    cs.set_low();
    block_for(Duration::from_micros(15));
    for d in data
    {
        let mut byte = [*d];
        spi.transfer_in_place(&mut byte);
        ack.wait_for_falling_edge();
        *d = byte[0];
    }
    block_for(Duration::from_micros(15));
    cs.set_high();
    block_for(Duration::from_micros(250));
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

fn ps2_poll(spi: &mut Spi<'_, SPI0, Blocking>, cs: &mut Output, ack: &mut Input) -> [u8; 9]
{
    // cs.set_low();
    // let data = [0x01, 0x42, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00];
    let mut out = [0x01, 0x42, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]; //[0x00u8; 9];
    tx_data_in_place(spi, cs, &mut out, ack);
    // spi.blocking_transfer_in_place(&mut out);
    // cs.set_high();
    out
}

fn ps2_enter_config(spi: &mut Spi<'_, SPI0, Blocking>, cs: &mut Output, ack: &mut Input)
{
    // cs.set_low();
    let data = [0x01, 0x43, 0x00, 0x01, 0x00];
    send_data(spi, cs, &data, ack);
    // spi.blocking_write(&data);
    // cs.set_high();
}

fn ps2_exit_config(spi: &mut Spi<'_, SPI0, Blocking>, cs: &mut Output, ack: &mut Input)
{
    // cs.set_low();
    let data = [0x01, 0x43, 0x00, 0x00, 0x5A, 0x5A, 0x5A, 0x5A, 0x5A];
    send_data(spi, cs, &data, ack);
    // spi.blocking_write(&data);
    // cs.set_high();
}

fn ps2_enable_analog_mode(spi: &mut Spi<'_, SPI0, Blocking>, cs: &mut Output, ack: &mut Input)
{
    // cs.set_low();
    let data = [0x01, 0x44, 0x00, 0x01, 0x03, 0x00, 0x00, 0x00, 0x00];
    send_data(spi, cs, &data, ack);
    // spi.blocking_write(&data);
    // cs.set_high();
}

fn ps2_send_all_pressures(spi: &mut Spi<'_, SPI0, Blocking>, cs: &mut Output, ack: &mut Input)
{
    // cs.set_low();
    let data = [0x01, 0x4F, 0x00, 0xFF, 0xFF, 0x03, 0x00, 0x00, 0x00];
    send_data(spi, cs, &data, ack);
    // spi.blocking_write(&data);
    // cs.set_high();
}


fn swap_byte_endienness(byte: u8) -> u8
{
    let mut out = 0x00u8;
    let mut input = byte;
    for i in 0..7
    {
        out <<= 1;
        out |= input & 0x01;
        input >>= 1;
    }
    out
}

impl<'d> WiredPs2In<'d> {
    pub fn new(
        mut spi: Spi<'d, SPI0, Blocking>,
        mut cs: Output<'d>,
        mut ack: Input<'d>
    ) -> Self {

        _ = ps2_poll(&mut spi, &mut cs, &mut ack);
        ps2_enter_config(&mut spi, &mut cs, &mut ack);
        ps2_enable_analog_mode(&mut spi, &mut cs, &mut ack);
        ps2_send_all_pressures(&mut spi, &mut cs, &mut ack);
        ps2_exit_config(&mut spi, &mut cs, &mut ack);

        WiredPs2In {
            spi,
            cs,
            ack
        }
    }

    pub fn get_state(&mut self) -> GuitarState {

        
        let mut data = ps2_poll(&mut self.spi, &mut self.cs, &mut self.ack);

        let mut count = 3;
        while data[1] == 0xFF && count > 0
        {
            count -= 1;
            data = ps2_poll(&mut self.spi, &mut self.cs, &mut self.ack);
        }
        let even = Instant::now().as_secs() % 2 == 0;
        let mils = Instant::now().as_millis() / 10;

        // let mut data = [0, 0, 0, 0, 0xff, 0, 0, 0, mils as u8];

        if data[1] == 0xFF && data[2] == 0xFF
        {
            let mut frets = 0u8;
            if data[2] == 0x00 { frets |= (1 << 1)}
            if data[3] == 0x00 { frets |= (1 << 5)}
            if data[4] == 0x00 { frets |= (1 << 4)}
            if data[5] == 0x00 { frets |= (1 << 6)}
            if data[6] == 0x00 { frets |= (1 << 7)}

        
            if even
            {
                data = [0, 0, 0, 0, frets, 0, 0, 0, mils as u8];
            }
        }



        let whammy = (127 - (data[8] & 127));


        GuitarState {
            upper_frets: [
                if (data[4] & (1 << 1)) != 0 { Pressed} else {Released},
                if (data[4] & (1 << 5)) != 0 { Pressed} else {Released},
                if (data[4] & (1 << 4)) != 0 { Pressed} else {Released},
                if (data[4] & (1 << 6)) != 0 { Pressed} else {Released},
                if (data[4] & (1 << 7)) != 0 { Pressed} else {Released},
                ButtonState::Released,
            ],

            select: if (data[3] & (1 << 0)) != 0 { Pressed} else {Released},
            start: if (data[3] & (1 << 3)) != 0 { Pressed} else {Released},

            strum: match (
                if (data[3] & (1 << 4)) != 0 { Pressed} else {Released},
                if (data[3] & (1 << 6)) != 0 { Pressed} else {Released},
            ) {
                (ButtonState::Pressed, ButtonState::Released) => StrumState::Up,
                (ButtonState::Released, ButtonState::Pressed) => StrumState::Down,
                _ => StrumState::Neutral,
            },

            home: match ((if (data[3] & (1 << 0)) != 0 { Pressed} else {Released}),
                        (if (data[3] & (1 << 3)) != 0 { Pressed} else {Released}))
                {
                (ButtonState::Pressed, ButtonState::Pressed) => ButtonState::Pressed,
                _ => ButtonState::Released,
            },

            whammy: (whammy as u16) << 8,

            lower_frets: Default::default(),
            tap_bar: Default::default(),
            tilt: if (data[3] & (1 << 0)) != 0 { 16384 } else { -16384},
            dpad: Default::default(),
        }
    }
}



// 1 Ye -> 6 ATT

// 2 Gr -> 7 CLK
// 3 Ba -> 1 DATA (MISO)
// 4 Bo -> 2 COMM (MOSI)
// 5 Bu -> 9 ACK // Not needed 

// 6 Re -> 4 GND
// 7 Or -> 5 3.3

// PS2 3 (Motor) Unused
// PS2 8 (No Connection)


// Red    -> Ground
// Orange -> 3.3v
// Brown  -> 19
// Green  -> 18
// Yellow -> 17
// Black  -> 16
