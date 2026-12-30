//! Asks Windows Hello if the owner of this Windows account is here. Only used when the password is forgotten.

use windows::core::{factory, HSTRING};
use windows::Security::Credentials::UI::{UserConsentVerificationResult as Answer, UserConsentVerifier, UserConsentVerifierAvailability as Ready};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::WinRT::IUserConsentVerifierInterop;
use windows_future::IAsyncOperation;

/// True when a PIN, a finger or a face is set up in Windows.
pub fn ready() -> bool {
    UserConsentVerifier::CheckAvailabilityAsync().and_then(|a| a.join()).is_ok_and(|a| a == Ready::Available)
}

/// Waits for the person. False when they cancel or Windows does not recognize them.
pub fn confirms(window: isize, why: &str) -> Result<bool, String> {
    let ask = || {
        let hello = factory::<UserConsentVerifier, IUserConsentVerifierInterop>()?;
        let answer: IAsyncOperation<Answer> = unsafe { hello.RequestVerificationForWindowAsync(HWND(window as _), &HSTRING::from(why))? };
        answer.join()
    };
    ask().map(|a| a == Answer::Verified).map_err(|e| e.to_string())
}
