// SPDX-License-Identifier: GPL-3.0-only
#[derive(prost::Message)]
pub(crate) struct Channel {
    #[prost(message, optional, tag = "2")]
    pub(crate) sensor: Option<SensorSource>,
}

#[derive(prost::Message)]
pub(crate) struct SensorSource {
    #[prost(message, repeated, tag = "1")]
    pub(crate) sensors: Vec<AdvertisedSensor>,
}

#[derive(prost::Message)]
pub(crate) struct AdvertisedSensor {
    #[prost(int32, required, tag = "1")]
    pub(crate) sensor_type: i32,
}

#[derive(prost::Message)]
pub(crate) struct SensorRequest {
    #[prost(int32, required, tag = "1")]
    pub(crate) sensor_type: i32,
    #[prost(int64, required, tag = "2")]
    pub(crate) min_update_period: i64,
}

#[derive(prost::Message)]
pub(crate) struct Status {
    #[prost(int32, optional, tag = "1")]
    pub(crate) status: Option<i32>,
}

#[derive(prost::Message)]
pub(crate) struct SensorError {
    #[prost(int32, required, tag = "1")]
    pub(crate) sensor_type: i32,
    #[prost(int32, required, tag = "2")]
    pub(crate) error_type: i32,
}

#[derive(prost::Message)]
pub(crate) struct LocationBatch {
    #[prost(message, repeated, tag = "1")]
    pub(crate) values: Vec<LocationData>,
}

#[derive(prost::Message)]
pub(crate) struct LocationData {
    #[prost(int32, optional, tag = "2")]
    pub(crate) latitude_e7: Option<i32>,
    #[prost(int32, optional, tag = "3")]
    pub(crate) longitude_e7: Option<i32>,
    #[prost(uint32, optional, tag = "4")]
    pub(crate) accuracy_e3: Option<u32>,
    #[prost(int32, optional, tag = "5")]
    pub(crate) altitude_e2: Option<i32>,
    #[prost(int32, optional, tag = "6")]
    pub(crate) speed_e3: Option<i32>,
    #[prost(int32, optional, tag = "7")]
    pub(crate) bearing_e6: Option<i32>,
}

#[derive(prost::Message)]
pub(crate) struct SpeedBatch {
    #[prost(message, repeated, tag = "3")]
    pub(crate) values: Vec<SpeedData>,
}

#[derive(prost::Message)]
pub(crate) struct SpeedData {
    #[prost(int32, optional, tag = "1")]
    pub(crate) speed_e3: Option<i32>,
    #[prost(bool, optional, tag = "2")]
    pub(crate) cruise_engaged: Option<bool>,
    #[prost(int32, optional, tag = "4")]
    pub(crate) cruise_set_speed: Option<i32>,
}

#[derive(prost::Message)]
pub(crate) struct FuelBatch {
    #[prost(message, repeated, tag = "6")]
    pub(crate) values: Vec<FuelData>,
}

#[derive(prost::Message)]
pub(crate) struct FuelData {
    #[prost(int32, optional, tag = "1")]
    pub(crate) fuel_level: Option<i32>,
    #[prost(int32, optional, tag = "2")]
    pub(crate) range: Option<i32>,
}

#[derive(prost::Message)]
pub(crate) struct ParkingBrakeBatch {
    #[prost(message, repeated, tag = "7")]
    pub(crate) values: Vec<ParkingBrakeData>,
}

#[derive(prost::Message)]
pub(crate) struct ParkingBrakeData {
    #[prost(bool, optional, tag = "1")]
    pub(crate) parking_brake: Option<bool>,
}

#[derive(prost::Message)]
pub(crate) struct GearBatch {
    #[prost(message, repeated, tag = "8")]
    pub(crate) values: Vec<GearData>,
}

#[derive(prost::Message)]
pub(crate) struct GearData {
    #[prost(int32, optional, tag = "1")]
    pub(crate) gear: Option<i32>,
}

#[derive(prost::Message)]
pub(crate) struct NightModeBatch {
    #[prost(message, repeated, tag = "10")]
    pub(crate) values: Vec<NightModeData>,
}

#[derive(prost::Message)]
pub(crate) struct NightModeData {
    #[prost(bool, optional, tag = "1")]
    pub(crate) night_mode: Option<bool>,
}

#[derive(prost::Message)]
pub(crate) struct GpsSatelliteBatch {
    #[prost(message, repeated, tag = "21")]
    pub(crate) values: Vec<GpsSatelliteData>,
}

#[derive(prost::Message)]
pub(crate) struct GpsSatelliteData {
    #[prost(int32, optional, tag = "1")]
    pub(crate) first_count: Option<i32>,
    #[prost(int32, optional, tag = "2")]
    pub(crate) second_count: Option<i32>,
}
