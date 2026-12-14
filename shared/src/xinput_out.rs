use embassy_rp::{
    peripherals::USB,
    usb::{Driver as UsbDriver, Endpoint},
};
use embassy_usb::{
    Builder, Config, UsbDevice,
    driver::{Direction, EndpointAddress},
};

use crate::guitar::{ButtonState, GuitarState};

use embassy_usb::driver::EndpointIn;

pub struct XInputOutputDevice<'a> {
    ep_in: Endpoint<'a, USB, embassy_rp::usb::In>,
    ep_out: Endpoint<'a, USB, embassy_rp::usb::Out>,
}

static XINPUT_VID: u16 = 0x045E;
static XINPUT_PID: u16 = 0x045E;

impl<'d> XInputOutputDevice<'d> {
    pub fn create(
        driver: UsbDriver<'d, USB>,
        config_descriptor_buf: &'d mut [u8],
        bos_descriptor_buf: &'d mut [u8],
        msos_descriptor_buf: &'d mut [u8],
        control_buf_buf: &'d mut [u8],
    ) -> (UsbDevice<'d, UsbDriver<'d, USB>>, Self) {
        // Create embassy-usb Config
        let mut config = Config::new(XINPUT_VID, XINPUT_PID);
        config.manufacturer = Some("CheersLuv");
        config.product = Some("PicoGH");
        config.serial_number = Some("1.0");
        config.max_power = 250;
        config.max_packet_size_0 = 64;
        config.device_release = 0x0100;

        config.device_class = 0xFF;
        config.device_sub_class = 0xFF;
        config.device_protocol = 0xFF;
        config.composite_with_iads = false;

        let mut builder = Builder::new(
            driver,
            config,
            config_descriptor_buf,
            bos_descriptor_buf,
            msos_descriptor_buf,
            control_buf_buf,
        );

        let mut func_builder = builder.function(0xFF, 0x5D, 0x01);
        let mut itf_builder = func_builder.interface();
        let mut alt = itf_builder.alt_setting(0xFF, 0x5D, 0x01, None);

        let ep_in =
            alt.endpoint_interrupt_in(Some(EndpointAddress::from_parts(1, Direction::In)), 32, 4);
        let ep_out =
            alt.endpoint_interrupt_out(Some(EndpointAddress::from_parts(2, Direction::Out)), 32, 4);

        drop(func_builder);

        let usb = builder.build();

        (
            usb,
            Self {
                ep_in: ep_in,
                ep_out: ep_out,
            },
        )
    }

    pub async fn send_report(&mut self, gamepad: &GuitarState) {
        let mut data: [u8; 20] = [0; 20];

        let _ = self.ep_in.write(&data).await;
    }
}
