//! Native PCML ownership example. main prepares a fictional target and never opens a socket.
//! An application can call execute_sample with its own authenticated client and this compiled schema.
use std::io::{self, Write};
use ts5250_hostserver::{
    program::{
        HostCapabilities,
        error::{ErrorKind, ProgramError},
        limits::{Budget, ProgramLimits},
        pcml::{self, CompiledSchema, InputValue, InputValues, PcmlSchema},
        values::Value,
        wire::MessageOption,
        xml::Document,
    },
    secret::SecretBytes,
};

/// Compile caller-owned UTF8 once; the graph keeps one erased source owner and borrowed metadata views.
pub fn compile_sample() -> Result<CompiledSchema, ProgramError> {
    let source = b"<pcml version='4.0'><program name='SAMPLE'><data name='INPUT' type='int' length='4' usage='input'/><data name='RESULT' type='int' length='4' usage='output'/></program></pcml>";
    let mut budget = Budget::new(ProgramLimits::default());
    let document = Document::parse(SecretBytes::new(source.to_vec()), &mut budget)?;
    CompiledSchema::compile(PcmlSchema::parse(document, &mut budget)?, &mut budget)
}

/// Build exact native values using a node from the same schema, with a separate caller admission budget.
fn sample_inputs(schema: &CompiledSchema) -> Result<InputValues<'_>, ProgramError> {
    let program = schema.programs().next().ok_or(ErrorKind::InvalidPcml)?;
    let input = program
        .node()
        .children()
        .next()
        .ok_or(ErrorKind::InvalidPcml)?;
    let mut budget = Budget::new(ProgramLimits::default());
    let input = InputValue::scalar(input, Value::I32(7), &mut budget)?;
    InputValues::new(program, vec![input], &mut budget)
}

/// Use an already authenticated client; this function is compiled with the client feature but main never calls it.
#[cfg(feature = "client")]
pub async fn execute_sample<'s>(
    client: &mut ts5250_hostserver::client::CommandClient,
    schema: &'s CompiledSchema,
) -> Result<
    ts5250_hostserver::client::PcmlOperationReply<'s>,
    ts5250_hostserver::client::OperationError,
> {
    use ts5250_hostserver::client::OperationError;
    let program = schema
        .programs()
        .next()
        .ok_or_else(|| OperationError::Input(ErrorKind::InvalidPcml.into()))?;
    let inputs = sample_inputs(schema).map_err(OperationError::Input)?;
    client
        .execute_pcml(program, inputs, MessageOption::All)
        .await
}

/// Show preparation without inventing authentication, capabilities from a host, or successful execution.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let schema = compile_sample()?;
    let inputs = sample_inputs(&schema)?;
    let capabilities = HostCapabilities {
        version: 0x70501,
        data_stream_level: 11,
        job_ccsid: 37,
    };
    let mut budget = Budget::new(ProgramLimits::default());
    let program = schema
        .programs()
        .next()
        .ok_or_else(|| ProgramError::new(ErrorKind::InvalidPcml))?;
    let prepared = pcml::prepare(
        program,
        inputs,
        capabilities,
        MessageOption::All,
        &mut budget,
    )?;
    // Output contains only bounded numeric metadata; schema names, values and frame bytes stay owned.
    writeln!(
        io::stdout().lock(),
        "{{\"prepared\":true,\"arguments\":{},\"frame_bytes\":{},\"network\":false}}",
        prepared.reply_plan().arguments().len(),
        prepared.frame_len()
    )?;
    Ok(())
}
