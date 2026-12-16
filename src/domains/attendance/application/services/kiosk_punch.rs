//! A tap at a kiosk: who stands there, whether the face is theirs, and the punch that follows.

use std::net::IpAddr;

use crate::domains::attendance::application::commands::{AtKiosk, ClockCommand};
use crate::domains::attendance::application::ports::{KioskCodes, Ports};
use crate::domains::attendance::application::services::machine_punches::open_site;
use crate::domains::attendance::application::services::record_punch;
use crate::domains::attendance::domain::repositories::{
    FaceRepository, KioskRepository, MachineRepository, PunchRepository,
};
use crate::domains::attendance::domain::{
    BiometricVerificationProvider, Connection, Direction, FaceEvidence, FaceFault, FacePolicy, FaceStatus, Identifier,
    Kiosk, Punch, PunchRefusal, Source, TapRefusal, assess,
};
use crate::domains::organization::{People as _, Person, Ports as _};
use crate::shared::tenancy::{Tenant, TenantScope};

/// What a kiosk shows after a tap.
pub struct Tapped {
    pub punch: Punch,
    pub person: Person,
}

pub type Outcome = laravel::Result<Result<Tapped, TapRefusal>>;

/// What one tap says. The direction is the kiosk's to leave out, and the time is the server's.
pub struct Tap<'a> {
    pub who: Identifier<'a>,
    pub photo: Vec<u8>,
    pub direction: Option<Direction>,
    pub client_key: String,
    /// Where the kiosk called from.
    pub from: IpAddr,
}

pub async fn tap(ports: &impl Ports, tenant: &Tenant, kiosk: &Kiosk, tap: Tap<'_>) -> Outcome {
    let scope = TenantScope::of(tenant);
    let now = laravel::now().timestamp();
    let Some(site) = open_site(ports, scope, kiosk.site_id).await? else {
        return Ok(Err(TapRefusal::Punch(PunchRefusal::NoSite)));
    };
    let people = ports.organization().people().all(scope).await?;
    let employee_id = match tap.who {
        Identifier::Pin(pin) => ports
            .machines()
            .pins(scope)
            .await?
            .into_iter()
            .find(|one| !pin.is_empty() && one.pin == pin)
            .map(|one| one.employee_id),
        Identifier::Code(code) => ports.kiosk_codes().read(tenant, code, now),
    };
    let Some(person) = employee_id.and_then(|id| people.into_iter().find(|one| one.id == id && !one.has_left)) else {
        return Ok(Err(TapRefusal::Unknown));
    };

    // Sent again after the answer was lost: the face is not asked about twice.
    if let Some(punch) = ports.punches().by_key(scope, person.id, &tap.client_key).await? {
        return Ok(Ok(Tapped { punch, person }));
    }
    let face = match compare(ports, scope, kiosk, person.id, &tap.photo).await? {
        Ok(face) => face,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let command = ClockCommand {
        direction: tap.direction.unwrap_or(Direction::In),
        source: Source::Kiosk,
        point: site.details.point,
        accuracy_m: None,
        mocked: false,
        connection: Connection::new(tap.from, None, None),
        kiosk: Some(AtKiosk {
            kiosk_id: kiosk.id,
            site_id: kiosk.site_id,
            auto_direction: tap.direction.is_none(),
            face,
        }),
        reason: None,
        device_at: None,
        client_key: tap.client_key,
        selfie: tap.photo,
    };

    Ok(
        match record_punch::record(ports, tenant, None, &person, command).await? {
            Ok(punch) => {
                ports.kiosks().seen(scope, kiosk.id).await?;

                Ok(Tapped { punch, person })
            }
            Err(refusal) => Err(TapRefusal::Punch(refusal)),
        },
    )
}

/// What the face in the photo comes to, for a kiosk that compares them.
async fn compare(
    ports: &impl Ports,
    scope: TenantScope,
    kiosk: &Kiosk,
    employee_id: u64,
    photo: &[u8],
) -> laravel::Result<Result<FaceEvidence, TapRefusal>> {
    if kiosk.face_policy == FacePolicy::Photo {
        return Ok(Ok(FaceEvidence::of(FaceStatus::NotChecked)));
    }
    let provider = ports.biometrics();
    if !provider.present() {
        return Ok(Ok(FaceEvidence::of(FaceStatus::Unavailable)));
    }
    // What another provider made of a face means nothing to this one.
    let stored = ports
        .faces()
        .of(scope, employee_id)
        .await?
        .filter(|face| face.provider == provider.name());
    let Some(stored) = stored else {
        return Ok(Ok(FaceEvidence::of(FaceStatus::NoReference)));
    };

    Ok(assess(provider.check(photo, &stored.reference).await).map_err(|_: FaceFault| TapRefusal::NoFace))
}

/// The code for the kiosk that someone's phone shows, and until when it is good. None for an account
/// that is no one's record.
pub async fn code_for(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &crate::shared::auth::User,
) -> laravel::Result<Option<(String, laravel::time::Timestamp)>> {
    use laravel::time::ToSpan;

    let scope = TenantScope::of(tenant);
    let Some(person) =
        crate::domains::organization::manage_delegations::person_of(ports.organization(), scope, actor.id).await?
    else {
        return Ok(None);
    };
    let until = laravel::now()
        .timestamp()
        .checked_add(crate::domains::attendance::domain::CODE_SECONDS.seconds())?;

    Ok(Some((ports.kiosk_codes().issue(tenant, person.id, until)?, until)))
}
