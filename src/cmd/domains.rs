// src/cmd/domains.rs — Custom domain command handlers.
//
// The lifecycle in command form:
//   domains create example.com          → TXT challenge
//   (publish the TXT record)
//   domains verify <id>                 → completed, or exact diagnosis
//   domains attach app.example.com …    → route carrying CNAME instructions
//   (publish the CNAME record)
//   domains refresh <route-id>          → activation converges in seconds

use crate::api::types::DomainRouteTargetRequest;
use crate::cli::*;
use crate::ctx::AppContext;
use crate::output::{self, table};

pub async fn handle(ctx: &AppContext, cmd: DomainsCommand) -> anyhow::Result<()> {
    ctx.require_api_key()?;
    match cmd {
        DomainsCommand::Create(args) => create(ctx, args).await,
        DomainsCommand::List => list(ctx).await,
        DomainsCommand::Get(args) => get(ctx, args).await,
        DomainsCommand::Verify(args) => verify(ctx, args).await,
        DomainsCommand::Delete(args) => delete(ctx, args).await,
        DomainsCommand::Attach(args) => attach(ctx, args).await,
        DomainsCommand::Routes => routes(ctx).await,
        DomainsCommand::Route(args) => route(ctx, args).await,
        DomainsCommand::Repoint(args) => repoint(ctx, args).await,
        DomainsCommand::Detach(args) => detach(ctx, args).await,
        DomainsCommand::Refresh(args) => refresh(ctx, args).await,
    }
}

async fn create(ctx: &AppContext, args: DomainsCreateArgs) -> anyhow::Result<()> {
    if args.domain.trim().is_empty() {
        anyhow::bail!("domain is required");
    }
    let verification = ctx.api.domains().create(args.domain.trim()).await?;
    output::print_or_json(ctx.output, &verification, || {
        println!("{}", table::domain_verification_detail_table(&verification));
        if verification.state == "pending" {
            if let Some(v) = &verification.verification {
                println!();
                println!(
                    "Publish this TXT record, then run: gravixlayer domains verify {}",
                    verification.id
                );
                println!("  {}  →  {}", v.name, v.value);
            }
        }
    });
    Ok(())
}

async fn list(ctx: &AppContext) -> anyhow::Result<()> {
    let domains = ctx.api.domains().list().await?;
    output::print_or_json(ctx.output, &domains, || {
        println!("{}", table::domain_verification_table(&domains));
    });
    Ok(())
}

async fn get(ctx: &AppContext, args: DomainsIdArgs) -> anyhow::Result<()> {
    crate::cmd::validate_resource_id(&args.verification_id, "verification")?;
    let verification = ctx.api.domains().get(&args.verification_id).await?;
    output::print_or_json(ctx.output, &verification, || {
        println!("{}", table::domain_verification_detail_table(&verification));
    });
    Ok(())
}

async fn verify(ctx: &AppContext, args: DomainsIdArgs) -> anyhow::Result<()> {
    crate::cmd::validate_resource_id(&args.verification_id, "verification")?;
    let result = ctx.api.domains().verify(&args.verification_id).await?;
    output::print_or_json(ctx.output, &result, || {
        println!("{}", table::domain_verify_result_table(&result));
    });
    // An incomplete verification is a truthful answer, not a transport
    // failure — but scripting callers need the distinction in the exit code.
    if !result.completed {
        anyhow::bail!("verification incomplete — see diagnosis above");
    }
    Ok(())
}

async fn delete(ctx: &AppContext, args: DomainsIdArgs) -> anyhow::Result<()> {
    crate::cmd::validate_resource_id(&args.verification_id, "verification")?;
    ctx.api.domains().delete(&args.verification_id).await?;
    output::print_or_json(
        ctx.output,
        &serde_json::json!({"deleted": args.verification_id}),
        || {
            println!("Deleted verification {}", args.verification_id);
            println!("Existing routes keep serving; new attaches need re-verification.");
        },
    );
    Ok(())
}

/// Exactly one target family — enforced client-side because the wire
/// contract rejects a body carrying both or neither.
fn target_request(
    runtime_id: &Option<String>,
    port: Option<u32>,
    agent_id: &Option<String>,
    hostname: Option<String>,
    project_id: &Option<String>,
) -> anyhow::Result<DomainRouteTargetRequest> {
    let has_runtime = runtime_id.is_some() || port.is_some();
    let has_agent = agent_id.is_some();
    if has_runtime == has_agent {
        anyhow::bail!(
            "exactly one target is required: --runtime-id with --port for a web service, or --agent-id for an agent endpoint"
        );
    }
    match (runtime_id, port) {
        (Some(_), None) => anyhow::bail!("--port is required with --runtime-id"),
        (None, Some(_)) => anyhow::bail!("--runtime-id is required with --port"),
        (Some(rt), Some(p)) if !(1..=65535).contains(&p) => {
            let _ = rt;
            anyhow::bail!("--port must be between 1 and 65535");
        }
        _ => {}
    }
    if let Some(rt) = runtime_id {
        crate::cmd::validate_resource_id(rt, "runtime")?;
    }
    if let Some(agent) = agent_id {
        crate::cmd::validate_resource_id(agent, "agent")?;
    }
    Ok(DomainRouteTargetRequest {
        hostname,
        runtime_id: runtime_id.clone(),
        port,
        agent_id: agent_id.clone(),
        project_id: project_id.clone(),
    })
}

async fn attach(ctx: &AppContext, args: DomainsAttachArgs) -> anyhow::Result<()> {
    if args.hostname.trim().is_empty() {
        anyhow::bail!("hostname is required");
    }
    let req = target_request(
        &args.runtime_id,
        args.port,
        &args.agent_id,
        Some(args.hostname.trim().to_string()),
        &args.project_id,
    )?;
    let route = ctx.api.domains().attach(&req).await?;
    output::print_or_json(ctx.output, &route, || {
        println!("{}", table::domain_route_detail_table(&route));
        if let Some(dns) = &route.dns {
            println!();
            println!(
                "Publish this CNAME record, then run: gravixlayer domains refresh {}",
                route.id
            );
            println!("  {}  →  {}", dns.name, dns.value);
        }
    });
    Ok(())
}

async fn routes(ctx: &AppContext) -> anyhow::Result<()> {
    let routes = ctx.api.domains().list_routes().await?;
    output::print_or_json(ctx.output, &routes, || {
        println!("{}", table::domain_route_table(&routes));
    });
    Ok(())
}

async fn route(ctx: &AppContext, args: DomainsRouteIdArgs) -> anyhow::Result<()> {
    crate::cmd::validate_resource_id(&args.route_id, "route")?;
    let route = ctx.api.domains().get_route(&args.route_id).await?;
    output::print_or_json(ctx.output, &route, || {
        println!("{}", table::domain_route_detail_table(&route));
    });
    Ok(())
}

async fn repoint(ctx: &AppContext, args: DomainsRepointArgs) -> anyhow::Result<()> {
    crate::cmd::validate_resource_id(&args.route_id, "route")?;
    let req = target_request(
        &args.runtime_id,
        args.port,
        &args.agent_id,
        None,
        &args.project_id,
    )?;
    let route = ctx.api.domains().repoint(&args.route_id, &req).await?;
    output::print_or_json(ctx.output, &route, || {
        println!("{}", table::domain_route_detail_table(&route));
    });
    Ok(())
}

async fn detach(ctx: &AppContext, args: DomainsRouteIdArgs) -> anyhow::Result<()> {
    crate::cmd::validate_resource_id(&args.route_id, "route")?;
    ctx.api.domains().detach(&args.route_id).await?;
    output::print_or_json(
        ctx.output,
        &serde_json::json!({"detached": args.route_id}),
        || {
            println!("Detached route {}", args.route_id);
        },
    );
    Ok(())
}

async fn refresh(ctx: &AppContext, args: DomainsRouteIdArgs) -> anyhow::Result<()> {
    crate::cmd::validate_resource_id(&args.route_id, "route")?;
    let route = ctx.api.domains().refresh(&args.route_id).await?;
    output::print_or_json(ctx.output, &route, || {
        println!("{}", table::domain_route_detail_table(&route));
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req(
        runtime_id: Option<&str>,
        port: Option<u32>,
        agent_id: Option<&str>,
    ) -> anyhow::Result<DomainRouteTargetRequest> {
        target_request(
            &runtime_id.map(str::to_string),
            port,
            &agent_id.map(str::to_string),
            None,
            &None,
        )
    }

    #[test]
    fn exactly_one_target_is_enforced() {
        assert!(req(Some("rt-1"), Some(8080), None).is_ok());
        assert!(req(None, None, Some("agent-9")).is_ok());
        assert!(
            req(Some("rt-1"), Some(8080), Some("agent-9")).is_err(),
            "both"
        );
        assert!(req(None, None, None).is_err(), "neither");
    }

    #[test]
    fn runtime_and_port_are_paired() {
        assert!(
            req(Some("rt-1"), None, None).is_err(),
            "runtime without port"
        );
        assert!(req(None, Some(8080), None).is_err(), "port without runtime");
    }

    #[test]
    fn port_range_is_the_wire_contract() {
        assert!(req(Some("rt-1"), Some(0), None).is_err());
        assert!(req(Some("rt-1"), Some(65536), None).is_err());
        assert!(req(Some("rt-1"), Some(1), None).is_ok());
        assert!(req(Some("rt-1"), Some(65535), None).is_ok());
    }

    #[test]
    fn path_injection_is_refused_before_the_wire() {
        assert!(req(Some("../escape"), Some(8080), None).is_err());
        assert!(req(None, None, Some("a/b")).is_err());
    }
}
