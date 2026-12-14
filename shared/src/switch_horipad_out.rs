use embassy_rp::{
    peripherals::USB,
    usb::{Driver as UsbDriver, Endpoint},
};
use embassy_usb::{
    Builder, Config, UsbDevice,
    driver::{Direction, EndpointAddress},
};
use embassy_usb::{
    Handler, UsbVersion,
    class::hid::ReportId,
    control::{InResponse, OutResponse, Recipient, Request, RequestType},
};
use static_cell::StaticCell;

use core::cell::RefCell;

extern crate alloc;
use embassy_usb::class::hid::State as HidState;
use embassy_usb::driver::EndpointIn;

use crate::guitar::{ButtonState, DpadState, GuitarState, StrumState};

pub struct SwitchHoriOutputDevice<'a> {
    ep_in: Endpoint<'a, USB, embassy_rp::usb::In>,
    ep_out: Endpoint<'a, USB, embassy_rp::usb::Out>,
    input_report: RefCell<[u8; 8]>,
    // state: HidState<'a>,
}

fn get_dpad_byte(dpad: &DpadState) -> u8 {
    match dpad {
        DpadState::Up => 0x00,
        DpadState::UpRight => 0x01,
        DpadState::Right => 0x02,
        DpadState::DownRight => 0x03,
        DpadState::Down => 0x04,
        DpadState::DownLeft => 0x05,
        DpadState::Left => 0x06,
        DpadState::UpLeft => 0x07,
        DpadState::Neutral => 0x08,
    }
}

const fn report_from_u16(value: u16) -> Result<ReportId, ()> {
    match value >> 8 {
        1 => Ok(ReportId::In(value as u8)),
        2 => Ok(ReportId::Out(value as u8)),
        3 => Ok(ReportId::Feature(value as u8)),
        _ => Err(()),
    }
}

static HORIPAD_VID: u16 = 0x0F0D;
static HORIPAD_PID: u16 = 0x00C1;

impl<'d> SwitchHoriOutputDevice<'d> {
    pub fn create(
        driver: UsbDriver<'d, USB>,
        state: &'d mut HidState<'d>,
        config_descriptor_buf: &'d mut [u8],
        bos_descriptor_buf: &'d mut [u8],
        msos_descriptor_buf: &'d mut [u8],
        control_buf_buf: &'d mut [u8],
    ) -> (UsbDevice<'d, UsbDriver<'d, USB>>, Self) {
        // Create embassy-usb Config
        let mut config = Config::new(HORIPAD_VID, HORIPAD_PID);
        config.manufacturer = Some("Valkyrylie");
        config.product = Some("Pico for Nintendo Switch");
        config.serial_number = None; //Some("1.0");//+9Some("1.0");
        config.max_power = 50;
        config.max_packet_size_0 = 64;
        config.bcd_usb = UsbVersion::TwoOne;
        config.device_release = 0x0108;

        config.device_class = 0x00;
        config.device_sub_class = 0x00;
        config.device_protocol = 0x00;
        config.composite_with_iads = false;

        let mut builder = Builder::new(
            driver,
            config,
            config_descriptor_buf,
            bos_descriptor_buf,
            msos_descriptor_buf,
            control_buf_buf,
        );

        let config = embassy_usb::class::hid::Config {
            report_descriptor: &SWITCH_HORI_HID_DESCRIPTOR,
            request_handler: None,
            poll_ms: 60,
            max_packet_size: 64,
        };

        let mut func_builder = builder.function(USB_CLASS_HID, 0x00, 0x00);
        let mut itf_builder = func_builder.interface();
        let itf_num = itf_builder.interface_number();
        let mut alt = itf_builder.alt_setting(USB_CLASS_HID, 0x00, 0x00, None);

        alt.descriptor(
            0x21,
            &[
                0x10,
                0x01,
                0x00,
                0x01,
                0x22,
                (SWITCH_HORI_HID_DESCRIPTOR.len() & 0xFF) as u8,
                (SWITCH_HORI_HID_DESCRIPTOR.len() >> 8 & 0xFF) as u8,
            ],
        );

        let ep_in =
            alt.endpoint_interrupt_in(Some(EndpointAddress::from_parts(1, Direction::In)), 64, 4);

        let ep_out =
            alt.endpoint_interrupt_out(Some(EndpointAddress::from_parts(2, Direction::Out)), 64, 4);

        drop(func_builder);

        let input_report = RefCell::new([0x00; 8]);

        static HANDLER_CELL: StaticCell<SwitchHoriHandler> = StaticCell::new();
        let handler = HANDLER_CELL.init(SwitchHoriHandler {
            ef_byte: 0x00,
            input_report: input_report.clone(),
        });
        builder.handler(handler);

        let usb = builder.build();

        (
            usb,
            Self {
                ep_in: ep_in,
                ep_out: ep_out,
                input_report: input_report,
                // state: state
            },
        )
    }

    pub async fn send_report(&mut self, gamepad: &GuitarState) {
        let mut data: [u8; 8] = [0; 8];

        let mut dpad = 0x00u8;
        // urdl

        let dpad_u = 1 << 0;
        let dpad_r = 1 << 1;
        let dpad_d = 1 << 2;
        let dpad_l = 1 << 3;

        if gamepad.upper_frets[0] == ButtonState::Pressed
            || gamepad.lower_frets[0] == ButtonState::Pressed
        {
            dpad |= dpad_l;
        }
        if gamepad.upper_frets[1] == ButtonState::Pressed
            || gamepad.lower_frets[1] == ButtonState::Pressed
        {
            dpad |= dpad_u;
        }
        if gamepad.upper_frets[2] == ButtonState::Pressed
            || gamepad.lower_frets[2] == ButtonState::Pressed
        {
            data[0] |= 1 << 0;
        }
        if gamepad.upper_frets[3] == ButtonState::Pressed
            || gamepad.lower_frets[3] == ButtonState::Pressed
        {
            data[0] |= 1 << 3;
        }
        if gamepad.upper_frets[4] == ButtonState::Pressed
            || gamepad.lower_frets[4] == ButtonState::Pressed
        {
            data[0] |= 1 << 2;
        }

        if gamepad.select == ButtonState::Pressed {
            data[1] |= 1 << 0
        }
        if gamepad.start == ButtonState::Pressed {
            data[1] |= 1 << 1
        }
        if gamepad.home == ButtonState::Pressed {
            data[1] |= 1 << 4
        }

        if gamepad.strum == StrumState::Up {
            data[0] |= 1 << 5
        }
        if gamepad.strum == StrumState::Down {
            data[0] |= 1 << 4
        }

        let dpad_ul = dpad_u | dpad_l;

        data[2] = get_dpad_byte(&DpadState::Neutral);
        if dpad == dpad_u {
            data[2] = get_dpad_byte(&DpadState::Up)
        };
        if dpad == dpad_l {
            data[2] = get_dpad_byte(&DpadState::Left)
        };
        if dpad == dpad_ul {
            data[2] = get_dpad_byte(&DpadState::UpLeft)
        };

        // Bits 0 -> 7
        // 0:  Y  B  A  X  L  R Lz Rz
        // 1:  -  + Ls Rs Hm Cp  0  0

        // 2: Dpad
        // 3: Lx
        // 4: Ly
        // 5: Rx
        // 6: Ry
        // 7: Unused (0x00)
        // + Is right/down

        data[3] = 0x80;
        data[4] = 0x80;
        data[5] = 0x80;
        data[6] = 0x80;
        data[7] = 0x00;

        self.input_report.borrow_mut().copy_from_slice(&data);

        let _ = self.ep_in.write(&data).await;
    }
}

struct SwitchHoriHandler {
    ef_byte: u8,
    input_report: RefCell<[u8; 8]>,
}

impl Handler for SwitchHoriHandler {
    fn reset(&mut self) {}

    fn control_out(&mut self, req: Request, data: &[u8]) -> Option<OutResponse> {
        match req.request {
            HID_REQ_SET_IDLE => Some(OutResponse::Accepted),
            HID_REQ_SET_REPORT =>
            // report type
            {
                match report_from_u16(req.value) {
                    Ok(_) => Some(OutResponse::Accepted),
                    Err(_) => Some(OutResponse::Rejected),
                }
            }
            HID_REQ_SET_PROTOCOL => {
                if req.value == 1 {
                    Some(OutResponse::Accepted)
                } else {
                    Some(OutResponse::Rejected) // UNSUPPORTED: Boot Protocol
                }
            }
            _ => Some(OutResponse::Rejected),
        }
    }

    fn control_in<'a>(&'a mut self, req: Request, buf: &'a mut [u8]) -> Option<InResponse<'a>> {
        match req.request {
            HID_REQ_GET_REPORT => {
                return match report_from_u16(req.value) {
                    Ok(report) => match report {
                        ReportId::In(_) => {
                            buf[0..27].copy_from_slice(&*self.input_report.borrow());
                            Some(InResponse::Accepted(&buf[0..27]))
                        }
                        ReportId::Out(_) => Some(InResponse::Rejected),
                        ReportId::Feature(f_id) => match f_id {
                            _ => Some(InResponse::Rejected),
                        },
                    },
                    Err(_) => Some(InResponse::Rejected),
                };
            }
            _ => {}
        }

        match (req.request_type, req.recipient) {
            (RequestType::Standard, Recipient::Interface) => match req.request {
                Request::GET_DESCRIPTOR => match (req.value >> 8) as u8 {
                    HID_DESC_DESCTYPE_HID_REPORT => {
                        Some(InResponse::Accepted(&SWITCH_HORI_HID_DESCRIPTOR))
                    }
                    HID_DESC_DESCTYPE_HID => Some(InResponse::Accepted(&[
                        0x09,
                        0x21,
                        0x10,
                        0x01,
                        0x00,
                        0x01,
                        0x22,
                        (SWITCH_HORI_HID_DESCRIPTOR_SIZE & 0xFF) as u8,
                        (SWITCH_HORI_HID_DESCRIPTOR_SIZE >> 8 & 0xFF) as u8,
                    ])),
                    _ => Some(InResponse::Rejected),
                },

                _ => Some(InResponse::Rejected),
            },
            (RequestType::Class, Recipient::Interface) => None,
            _ => None,
        }
    }
}

const SWITCH_HORI_HID_DESCRIPTOR_SIZE: usize = SWITCH_HORI_HID_DESCRIPTOR.len();
const SWITCH_HORI_HID_DESCRIPTOR: [u8; 80] = [
    0x05, 0x01, // Usage Page (Generic Desktop Ctrls)
    0x09, 0x05, // Usage (Game Pad)
    0xA1, 0x01, // Collection (Application)
    0x15, 0x00, //   Logical Minimum (0)
    0x25, 0x01, //   Logical Maximum (1)
    0x35, 0x00, //   Physical Minimum (0)
    0x45, 0x01, //   Physical Maximum (1)
    0x75, 0x01, //   Report Size (1)
    0x95, 0x0E, //   Report Count (14)
    0x05, 0x09, //   Usage Page (Button)
    0x19, 0x01, //   Usage Minimum (0x01)
    0x29, 0x0E, //   Usage Maximum (0x0E)
    0x81, 0x02, //   Input (Data,Var,Abs,No Wrap,Linear,Preferred State,No Null Position)
    0x95, 0x02, //   Report Count (2)
    0x81, 0x01, //   Input (Const,Array,Abs,No Wrap,Linear,Preferred State,No Null Position)
    0x05, 0x01, //   Usage Page (Generic Desktop Ctrls)
    0x25, 0x07, //   Logical Maximum (7)
    0x46, 0x3B, 0x01, //   Physical Maximum (315)
    0x75, 0x04, //   Report Size (4)
    0x95, 0x01, //   Report Count (1)
    0x65, 0x14, //   Unit (System: English Rotation, Length: Centimeter)
    0x09, 0x39, //   Usage (Hat switch)
    0x81, 0x42, //   Input (Data,Var,Abs,No Wrap,Linear,Preferred State,Null State)
    0x65, 0x00, //   Unit (None)
    0x95, 0x01, //   Report Count (1)
    0x81, 0x01, //   Input (Const,Array,Abs,No Wrap,Linear,Preferred State,No Null Position)
    0x26, 0xFF, 0x00, //   Logical Maximum (255)
    0x46, 0xFF, 0x00, //   Physical Maximum (255)
    0x09, 0x30, //   Usage (X)
    0x09, 0x31, //   Usage (Y)
    0x09, 0x32, //   Usage (Z)
    0x09, 0x35, //   Usage (Rz)
    0x75, 0x08, //   Report Size (8)
    0x95, 0x04, //   Report Count (4)
    0x81, 0x02, //   Input (Data,Var,Abs,No Wrap,Linear,Preferred State,No Null Position)
    0x75, 0x08, //   Report Size (8)
    0x95, 0x01, //   Report Count (1)
    0x81, 0x01, //   Input (Const,Array,Abs,No Wrap,Linear,Preferred State,No Null Position)
    0xC0, // End Collection
];

const USB_CLASS_HID: u8 = 0x03;
const USB_SUBCLASS_NONE: u8 = 0x00;
const USB_PROTOCOL_NONE: u8 = 0x00;

// HID
const HID_DESC_DESCTYPE_HID: u8 = 0x21;
const HID_DESC_DESCTYPE_HID_REPORT: u8 = 0x22;
const HID_DESC_SPEC_1_10: [u8; 2] = [0x10, 0x01];
const HID_DESC_COUNTRY_UNSPEC: u8 = 0x00;

const HID_REQ_SET_IDLE: u8 = 0x0a;
const HID_REQ_GET_IDLE: u8 = 0x02;
const HID_REQ_GET_REPORT: u8 = 0x01;
const HID_REQ_SET_REPORT: u8 = 0x09;
const HID_REQ_GET_PROTOCOL: u8 = 0x03;
const HID_REQ_SET_PROTOCOL: u8 = 0x0b;

const HID_REPORT_TYPE_INPUT: u8 = 1;
const HID_REPORT_TYPE_OUTPUT: u8 = 2;
const HID_REPORT_TYPE_FEATURE: u8 = 3;
