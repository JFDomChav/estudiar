//! Modalidades pedagógicas del proyecto **Estudiar**.
//!
//! Cada modalidad implementa el contrato [`estudiar_core::Modality`] y define
//! *cómo* enseña el modelo. [`default_registry`] reúne las disponibles; añadir
//! una nueva es tan simple como crear un módulo e incluirlo en el registro.

mod exam;
mod feynman;
mod pedagogy;
mod prompt;
mod socratic;

pub use exam::ExamModality;
pub use feynman::FeynmanModality;
pub use pedagogy::PedagogyModality;
pub use socratic::SocraticModality;

use estudiar_core::ModalityRegistry;

/// Construye el registro con las modalidades incluidas de serie.
pub fn default_registry() -> ModalityRegistry {
    ModalityRegistry::new(vec![
        Box::new(PedagogyModality::new()),
        Box::new(SocraticModality::new()),
        Box::new(FeynmanModality::new()),
        Box::new(ExamModality::new()),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registro_contiene_las_modalidades_esperadas() {
        let registry = default_registry();
        assert_eq!(registry.len(), 4);
        assert!(registry.get("pedagogia").is_some());
        assert!(registry.get("socratica").is_some());
        assert!(registry.get("feynman").is_some());
        assert!(registry.get("examen").is_some());
        assert!(registry.get("inexistente").is_none());
    }
}
