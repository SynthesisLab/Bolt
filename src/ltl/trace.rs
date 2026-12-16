use std::{collections::HashMap, fs::File, io::Read, path::Path};

use serde::Deserialize;

use crate::{
    formula::tree::{FormulaTree, parse_ltl_formula},
    ops::{binary::LtlBinaryOp, unary::LtlUnaryOp},
};

use super::cs::CharSeq;

#[derive(Debug, Clone)]
pub struct Instance {
    pub traces: Vec<Trace>,
    pub atomic_propositions: Vec<String>,
    pub target: Vec<bool>,
    pub operators: Operators,
    pub formula: Option<FormulaTree>,
}

/// Stores the [`CharSeq`] of each atomic_proposition on a given trace.
#[derive(Debug, PartialEq, Eq, Hash, Clone)]
pub struct Trace {
    pub atomic_propositions: Box<[CharSeq]>,
}

#[derive(Debug, PartialEq, Eq, Clone)]
pub struct Operators {
    pub(crate) unary: Vec<LtlUnaryOp>,
    pub(crate) binary: Vec<LtlBinaryOp>,
}

impl Operators {
    pub(crate) fn filter_bool(mut self) -> Self {
        self.unary.retain(|op| op.is_boolean_monotone());
        self.binary.retain(|op| op.is_boolean_monotone());
        self
    }

    fn all() -> Self {
        Self {
            unary: LtlUnaryOp::all(),
            binary: LtlBinaryOp::all(),
        }
    }

    /// Operators for an instance: strong next is dropped when all traces are
    /// infinite (lassos), since strong and weak next coincide there.
    fn for_traces(traces: &[Trace]) -> Self {
        let mut ops = Self::all();
        let all_lassos = traces
            .iter()
            .all(|t| t.atomic_propositions.iter().all(|cs| cs.is_lasso()));
        if all_lassos {
            ops.unary.retain(|op| *op != LtlUnaryOp::StrongNext);
        }
        ops
    }

    pub fn len(&self) -> usize {
        self.unary.len() + self.binary.len()
    }
}

pub fn traces_from_file(fname: impl AsRef<Path>) -> Instance {
    let mut file = File::open(fname).expect("Failed to open trace file");

    let mut buf = String::new();
    file.read_to_string(&mut buf)
        .expect("Failed to read trace file.");

    parse_traces(&buf)
}

pub fn parse_traces(buf: &str) -> Instance {
    let parsed_input: ParsedInput = serde_json::from_str(buf).expect("Failed to parse input json");
    assert!(
        parsed_input.max_length_traces <= 64,
        "Input traces are too long: {} (max 64)",
        parsed_input.max_length_traces
    );

    let traces: Option<Vec<_>> = parsed_input
        .positive_traces
        .into_iter()
        .map(|pt| pt.traces_vec_from_atomic_props(&parsed_input.atomic_propositions))
        .chain(
            parsed_input
                .negative_traces
                .into_iter()
                .map(|pt| pt.traces_vec_from_atomic_props(&parsed_input.atomic_propositions)),
        )
        .collect();
    let traces = traces.expect("Incorrect traces format");

    let target: Vec<_> = (0..parsed_input.number_positive_traces)
        .map(|_| true)
        .chain((0..parsed_input.number_negative_traces).map(|_| false))
        .collect();

    // Operators filtering is not implemented in current input format.
    let operators = Operators::for_traces(&traces);

    let formula = parsed_input
        .smallest_known_formula
        .into_iter()
        .flat_map(|expr| parse_ltl_formula(&expr, &parsed_input.atomic_propositions))
        .next();

    Instance {
        traces,
        atomic_propositions: parsed_input.atomic_propositions,
        target,
        operators,
        formula,
    }
}

/// A trace in the input file: either a finite trace, given as a map from
/// atomic propositions to their values, or a lasso-shaped infinite trace
/// `prefix · cycle^ω`, given by two such maps.
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum ParsedTrace {
    Lasso {
        prefix: HashMap<String, Vec<usize>>,
        cycle: HashMap<String, Vec<usize>>,
    },
    Finite(HashMap<String, Vec<usize>>),
}

fn to_bool(x: &usize) -> bool {
    match *x {
        0 => false,
        1 => true,
        _ => panic!("Unexpected literal in traces definition"),
    }
}

/// Converts a vector of 0/1 ints to a CharSeq (finite trace).
fn vec_to_cs(v: &Vec<usize>) -> CharSeq {
    v.iter().map(to_bool).collect()
}

impl ParsedTrace {
    pub fn traces_vec_from_atomic_props(&self, atomic_propositions: &[String]) -> Option<Trace> {
        let char_seqs: Option<Box<[CharSeq]>> = match self {
            ParsedTrace::Finite(map) => atomic_propositions
                .iter()
                .map(|s| map.get(s).map(vec_to_cs))
                .collect(),
            ParsedTrace::Lasso { prefix, cycle } => atomic_propositions
                .iter()
                .map(|s| {
                    let (p, c) = (prefix.get(s)?, cycle.get(s)?);
                    assert!(!c.is_empty(), "Empty cycle in lasso trace");
                    Some(CharSeq::from_lasso(p.iter().map(to_bool), c.iter().map(to_bool)))
                })
                .collect(),
        };
        let char_seqs = char_seqs?;
        // All atomic propositions must have the same lengths on a given trace.
        let lens: Vec<_> = char_seqs.iter().map(|cs| (cs.len(), cs.is_lasso())).collect();
        assert!(
            lens.windows(2).all(|w| w[0] == w[1]),
            "Atomic propositions have different lengths in a trace"
        );
        Some(Trace {
            atomic_propositions: char_seqs,
        })
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct ParsedInput {
    positive_traces: Vec<ParsedTrace>,
    negative_traces: Vec<ParsedTrace>,
    atomic_propositions: Vec<String>,
    smallest_known_formula: Option<String>,
    number_positive_traces: usize,
    number_negative_traces: usize,
    max_length_traces: usize,
}

#[cfg(test)]
mod test {
    use super::*;

    #[test]
    fn convert_vec_to_cs() {
        let v = vec![1, 0, 1];
        let cs = vec_to_cs(&v);
        assert_eq!(cs.len(), 3);
        assert_eq!(cs, CharSeq::from_lasso([true, false, true], []));
    }

    #[test]
    fn parsing() {
        let buf = r#"
{
    "positive_traces": [
        {
            "a0": [0, 1, 1, 0],
            "a1": [0, 1, 0, 1]
        }
    ],
    "negative_traces": [
        {
            "a0": [1, 1, 1, 0],
            "a1": [0, 1, 0, 1]
        },
        {
            "a0": [0, 1, 1, 0],
            "a1": [0, 1, 1, 1]
        },
        {
            "a0": [0, 1, 1, 1],
            "a1": [0, 1, 0, 1]
        },
        {
            "a0": [0, 1, 1, 0],
            "a1": [0, 1, 0, 0]
        }
    ],
    "smallest_known_formula": "",
    "generating_formula": "",
    "generating_seed": "",
    "original_repository": "https://github.com/MojtabaValizadeh/ltl-learning-on-gpus",
    "name": "",
    "atomic_propositions": ["a0","a1"],
    "number_atomic_propositions": 2,
    "number_traces": 5,
    "number_positive_traces": 1,
    "number_negative_traces": 4,
    "max_length_traces": 4,
    "trace_type": "finite"
}"#;
        let _res = parse_traces(buf);
    }

    #[test]
    fn parsing_lasso() {
        // Positive: a0 = 0 (1)^w, so G F a0 holds. Negative: a0 = 1 (0)^w.
        let buf = r#"
{
    "positive_traces": [
        {"prefix": {"a0": [0], "a1": [1]}, "cycle": {"a0": [1], "a1": [0]}}
    ],
    "negative_traces": [
        {"prefix": {"a0": [1], "a1": [1]}, "cycle": {"a0": [0], "a1": [0]}}
    ],
    "atomic_propositions": ["a0", "a1"],
    "number_positive_traces": 1,
    "number_negative_traces": 1,
    "max_length_traces": 2,
    "trace_type": "infinite"
}"#;
        let inst = parse_traces(buf);
        assert_eq!(inst.traces.len(), 2);
        assert!(inst.traces[0].atomic_propositions[0].is_lasso());
        assert!(!inst.operators.unary.contains(&LtlUnaryOp::StrongNext));
        let a0 = inst.traces[0].atomic_propositions[0];
        assert!(a0.finally().globally().accepts());
        let a0 = inst.traces[1].atomic_propositions[0];
        assert!(!a0.finally().globally().accepts());
    }
}
