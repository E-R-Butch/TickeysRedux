//! Route notifications are only signals. All stream work stays on the
//! audio worker, outside the Windows MMDevice callback and UI threads.
use windows::{
    Win32::{
        Media::Audio::*,
        System::Com::{
            CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
        },
        UI::Shell::PropertiesSystem::PROPERTYKEY,
    },
    core::{PCWSTR, Result, implement},
};
use windows_sys::Win32::{Foundation::HWND, UI::WindowsAndMessaging::PostMessageW};

#[implement(IMMNotificationClient)]
struct Changes(usize);

impl Changes {
    fn signal(&self) {
        unsafe {
            PostMessageW(self.0 as HWND, super::ROUTE_CHANGED, 0, 0);
        }
    }
}

#[allow(non_snake_case)]
impl IMMNotificationClient_Impl for Changes {
    fn OnDefaultDeviceChanged(&self, flow: EDataFlow, role: ERole, _: &PCWSTR) -> Result<()> {
        // cpal 0.15 WASAPI opens eRender / eConsole, not the communications endpoint.
        if flow == eRender && role == eConsole {
            self.signal();
        }
        Ok(())
    }

    fn OnPropertyValueChanged(&self, _: &PCWSTR, key: &PROPERTYKEY) -> Result<()> {
        if *key == PKEY_AudioEngine_DeviceFormat {
            self.signal();
        }
        Ok(())
    }

    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
        Ok(())
    }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
}

struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe {
            CoUninitialize();
        }
    }
}

pub struct Watch {
    enumerator: IMMDeviceEnumerator,
    client: IMMNotificationClient,
    // Keep COM initialized until both interfaces have been released.
    _apartment: Apartment,
}

impl Watch {
    pub fn new(hwnd: HWND) -> Result<Self> {
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
            let apartment = Apartment;
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let client: IMMNotificationClient = Changes(hwnd as usize).into();
            enumerator.RegisterEndpointNotificationCallback(&client)?;
            Ok(Self {
                enumerator,
                client,
                _apartment: apartment,
            })
        }
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        unsafe {
            let _ = self
                .enumerator
                .UnregisterEndpointNotificationCallback(&self.client);
        }
    }
}
