
use core::{future, pin};

use embassy_executor::Spawner;
use embassy_futures::join::join;
use embassy_rp::adc::{AdcPin, Blocking};
use embassy_rp::adc::{Adc, Channel, Config};
use embassy_rp::gpio::{AnyPin, Input, Level, Output, Pin, Pull};
use embassy_rp::i2c::Config as I2cConfig;
use embassy_rp::pac::Interrupt::PIO0_IRQ_1;
use embassy_rp::peripherals::{
    ADC, I2C0, I2C1, PIN_0, PIN_1, PIN_10, PIN_11, PIN_12, PIN_13, PIN_14, PIN_16, PIN_17, PIN_18, PIN_19, PIN_20, PIN_21, PIN_22, PIN_27, PIN_28, SPI0, SPI1, USB
};
use embassy_rp::pio::Direction::Out;
use embassy_rp::spi::Spi;
use embassy_rp::usb::{Driver as UsbDriver, InterruptHandler};
use embassy_rp::{Peripherals, bind_interrupts, i2c};
use embassy_time::{Duration, Ticker, Timer};

use embassy_usb::class::hid::State as HidState;
use crate::guitar::ButtonState;
use crate::i2c_helpers::I2cBlocking;
use crate::ps3_gh_out::Ps3GhOutputDevice;
use crate::switch_horipad_out::SwitchHoriOutputDevice;
use crate::wired_kramer_in::{self, WiredKramerIn};
use crate::wired_wt_in::{MPU6050, WiredWtIn};
use crate::wired_ps2_in::{WiredPs2In};
use crate::xinput_out::XInputOutputDevice;


use {defmt_rtt as _, panic_probe as _};
bind_interrupts!(struct Irqs {
    USBCTRL_IRQ => InterruptHandler<USB>;
});

use embedded_alloc::LlffHeap as Heap;
#[global_allocator]
static HEAP: Heap = Heap::empty();

// Peri<'static, PIN_19>

fn get_gpio_input(p: &Peripherals, pin_num: u8, pull: Pull) -> Option<Input<'static>> {
    unsafe {
        match pin_num {
            0 => Some(Input::new(p.PIN_0.clone_unchecked(), pull)),
            _ => None,
        }
    }
}

unsafe fn get_input_ps2<'a>() -> WiredPs2In<'a> {


    let miso = PIN_16::steal();
    let mosi = PIN_19::steal();
    let clk = PIN_18::steal();
    let cs = PIN_17::steal();

    let ack = PIN_20::steal();
    let ack = Input::new(ack, Pull::Up);

    // create SPI
    let mut config = embassy_rp::spi::Config::default();
    config.frequency = 10_000;
    config.polarity = embassy_rp::spi::Polarity::IdleHigh;
    config.phase = embassy_rp::spi::Phase::CaptureOnSecondTransition;

    let mut spi = Spi::new_blocking(SPI0::steal(), clk, mosi, miso, config);

    WiredPs2In::new(spi, Output::new(cs, Level::High), ack)

}

unsafe fn get_kramer_input<'a>() -> WiredKramerIn<'a> {

    let mut adc = Adc::new_blocking(ADC::steal(), Config::default());
    //Adc::new(p.ADC, Irqs, Config::default());
    let mut whammy_pin = Channel::new_pin(
            PIN_28::steal(), 
            Pull::None);

    // Channel::new_pin(, pull)

    let mut input = WiredKramerIn::new(
        Some(Input::new( AnyPin::steal(wired_kramer_in::GP_FRET_1), Pull::Up)),
        Some(Input::new( AnyPin::steal(wired_kramer_in::GP_FRET_2), Pull::Up)),
        Some(Input::new( AnyPin::steal(wired_kramer_in::GP_FRET_3), Pull::Up)),
        Some(Input::new( AnyPin::steal(wired_kramer_in::GP_FRET_4), Pull::Up)),
        Some(Input::new( AnyPin::steal(wired_kramer_in::GP_FRET_5), Pull::Up)),
        Some(Input::new( AnyPin::steal(wired_kramer_in::GP_START), Pull::Up)),
        Some(Input::new( AnyPin::steal(wired_kramer_in::GP_SELECT), Pull::Up)),
        Some(Input::new( AnyPin::steal(wired_kramer_in::GP_STRUM_U), Pull::Up)),
        Some(Input::new( AnyPin::steal(wired_kramer_in::GP_STRUM_D), Pull::Up)),
        Some(Input::new( AnyPin::steal(wired_kramer_in::GP_TILT), Pull::Up)),
        Some((whammy_pin, adc)),
    );

    input
}

unsafe fn get_input<'a>() -> WiredWtIn<'a> {
    let mut i2c = i2c::I2c::new_blocking(
        I2C0::steal(),
        PIN_1::steal(),
        PIN_0::steal(),
        I2cConfig::default(),
    );
    let mut i2c = I2cBlocking::I2C0(i2c);
    let mut adc = Adc::new_blocking(ADC::steal(), Config::default());

    //Adc::new(p.ADC, Irqs, Config::default());
    let pin = PIN_27::steal();
    let mut p27 = Channel::new_pin(pin, Pull::None);

    let mut input = WiredWtIn::new(
        Some(Input::new(AnyPin::steal(18), Pull::Up)),
        Some(Input::new(AnyPin::steal(19), Pull::Up)),
        Some(Input::new(AnyPin::steal(20), Pull::Up)),
        Some(Input::new(AnyPin::steal(21), Pull::Up)),
        Some(Input::new(AnyPin::steal(22), Pull::Up)),
        Some(Input::new(AnyPin::steal(13), Pull::Up)),
        Some(Input::new(AnyPin::steal(14), Pull::Up)),
        Some(Input::new(AnyPin::steal(16), Pull::Up)),
        Some(Input::new(AnyPin::steal(17), Pull::Up)),
        None,
        None,
        None,
        None,
        Some(MPU6050::new(i2c)),
        Some((p27, adc)),
    );

    input
}

pub async fn main<F>(_spawner: Spawner, bootsel: F)
where F: Fn()
{

    {
        use core::mem::MaybeUninit;
        const HEAP_SIZE: usize = 128 * 1024; // 128KiB Heap
        static mut HEAP_MEM: [MaybeUninit<u8>; HEAP_SIZE] = [MaybeUninit::uninit(); HEAP_SIZE];
        let ptr = &raw mut HEAP_MEM;
        unsafe {
            HEAP.init(ptr as usize, HEAP_SIZE);
        }
    }

    let p: Peripherals = embassy_rp::init(Default::default());
    // Create the driver, from the HAL.
    let driver = UsbDriver::new(p.USB, Irqs);

    Timer::after_millis(20).await;
    let mut input;
    unsafe {
        input = get_input_ps2();
    }

    Timer::after_millis(20).await;
    let pad = input.get_state();

    // {
    //     if pad.upper_frets[2] == ButtonState::Pressed
    //         && pad.upper_frets[3] == ButtonState::Pressed
    //         && pad.upper_frets[4] == ButtonState::Pressed
    //     {
    //         bootsel();
    //     }
    // }

    let mut config_descriptor = [0; 256];
    let mut bos_descriptor = [0; 256];
    let mut msos_descriptor = [0; 256];
    let mut control_buf = [0; 64];

    let mut state = HidState::new();

    if pad.upper_frets[1] == ButtonState::Pressed {
        let (mut usb, mut device) = SwitchHoriOutputDevice::create(
            driver,
            &mut state,
            &mut config_descriptor,
            &mut bos_descriptor,
            &mut msos_descriptor,
            &mut control_buf,
        );

        let usb_fut = usb.run();

        let send_rep = async {
            let mut ticker = Ticker::every(Duration::from_millis(5));
            loop {
                let pad = input.get_state();
                device.send_report(&pad).await;
                ticker.next().await;
            }
        };

        join(usb_fut, send_rep).await;
    } else {
        let (mut usb, mut device) = Ps3GhOutputDevice::create(
            driver,
            &mut state,
            &mut config_descriptor,
            &mut bos_descriptor,
            &mut msos_descriptor,
            &mut control_buf,
        );

        let usb_fut = usb.run();

        let send_rep = async {
            let mut ticker = Ticker::every(Duration::from_millis(30));
            loop {

                let pad = input.get_state();
                device.send_report(&pad).await;
                ticker.next().await;
            }
        };

        join(usb_fut, send_rep).await;
    }

    // reset_to_usb_boot(0, 0);
}

