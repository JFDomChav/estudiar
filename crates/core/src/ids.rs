//! Identificadores tipados (newtypes sobre [`uuid::Uuid`]).
//!
//! Usar tipos distintos para sesiones y mensajes evita mezclarlos por error.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

macro_rules! id_type {
    ($(#[$meta:meta])* $name:ident) => {
        $(#[$meta])*
        #[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $name(Uuid);

        impl $name {
            /// Genera un identificador nuevo (v4, aleatorio).
            pub fn new() -> Self {
                Self(Uuid::new_v4())
            }

            /// Identificador nulo (todo ceros). Útil como valor de relleno.
            pub fn nil() -> Self {
                Self(Uuid::nil())
            }

            /// Envuelve un [`Uuid`] ya existente.
            pub fn from_uuid(uuid: Uuid) -> Self {
                Self(uuid)
            }

            /// Devuelve el [`Uuid`] interno.
            pub fn as_uuid(&self) -> Uuid {
                self.0
            }
        }

        impl Default for $name {
            fn default() -> Self {
                Self::new()
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{}", self.0)
            }
        }

        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{}({})", stringify!($name), self.0)
            }
        }

        impl FromStr for $name {
            type Err = uuid::Error;

            fn from_str(s: &str) -> Result<Self, Self::Err> {
                Ok(Self(Uuid::parse_str(s)?))
            }
        }
    };
}

id_type!(
    /// Identificador de una sesión de estudio (contenedor de chats).
    WorkspaceId
);

id_type!(
    /// Identificador de una conversación dentro de una sesión.
    SessionId
);

id_type!(
    /// Identificador de un mensaje.
    MessageId
);
