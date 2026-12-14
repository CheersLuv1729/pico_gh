use embassy_rp::{
    i2c::{Blocking, I2c},
    peripherals::{I2C0, I2C1},
};

pub enum I2cBlocking {
    I2C0(I2c<'static, I2C0, Blocking>),
    I2C1(I2c<'static, I2C1, Blocking>),
}

impl I2cBlocking {
    pub fn write(
        &mut self,
        address: impl Into<u16>,
        write: &[u8],
    ) -> Result<(), embassy_rp::i2c::Error> {
        match self {
            I2cBlocking::I2C0(i2c) => i2c.blocking_write(address, write),
            I2cBlocking::I2C1(i2c) => i2c.blocking_write(address, write),
        }
    }

    pub fn read(
        &mut self,
        address: impl Into<u16>,
        read: &mut [u8],
    ) -> Result<(), embassy_rp::i2c::Error> {
        match self {
            I2cBlocking::I2C0(i2c) => i2c.blocking_read(address, read),
            I2cBlocking::I2C1(i2c) => i2c.blocking_read(address, read),
        }
    }

    pub fn write_read(
        &mut self,
        address: impl Into<u16>,
        write: &[u8],
        read: &mut [u8],
    ) -> Result<(), embassy_rp::i2c::Error> {
        match self {
            I2cBlocking::I2C0(i2c) => i2c.blocking_write_read(address, write, read),
            I2cBlocking::I2C1(i2c) => i2c.blocking_write_read(address, write, read),
        }
    }
}
