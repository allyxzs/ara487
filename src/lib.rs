//! ARA 487 · Bateria — saúde da bateria, lida no frasco.
//!
//! Ferramenta 100% local: lê `/sys/class/power_supply` (somente leitura),
//! calcula carga, desgaste, ciclos e estimativas de tempo, e mantém um
//! histórico em arquivo local. Nada sai da máquina; o servidor web escuta
//! apenas em `127.0.0.1:4870`. Sem crates externas: só a stdlib do Rust.

pub mod grafico;
pub mod historico;
pub mod nucleo;
pub mod web;

pub use nucleo::{dados_demo, ler_power_supply, relatorio_json, relatorio_texto, Bateria};

/// Porta padrão do laboratório (somente 127.0.0.1).
pub const PORTA: u16 = 4870;

/// Raiz padrão do sysfs de fontes de energia no Linux.
pub const RAIZ_SYS: &str = "/sys/class/power_supply";
