use std::rc::Rc;

use wl_proxy::baseline::Baseline;
use wl_proxy::object::ObjectCoreApi;
use wl_proxy::protocols::ObjectInterface;
use wl_proxy::protocols::viewporter::wp_viewport::WpViewport;
use wl_proxy::protocols::viewporter::wp_viewporter::{WpViewporter, WpViewporterHandler};
use wl_proxy::protocols::wayland::wl_registry::{WlRegistry, WlRegistryHandler};
use wl_proxy::protocols::wayland::wl_subcompositor::{WlSubcompositor, WlSubcompositorHandler};
use wl_proxy::protocols::wayland::wl_subsurface::WlSubsurface;
use wl_proxy::protocols::wayland::wl_surface::WlSurface;
use wl_proxy::state::State;

use super::{AppViewport, ClientWpViewporter, Kept, mirror_deferred, settle_forwarded};
use crate::proxy::output::ProxyRegistry;
use crate::proxy::registry::ClientWlSubcompositor;
use crate::proxy::routing::Routing;
use crate::settings::PanelSettings;

/// A display-free state: the test mints proxy objects without a
/// compositor (`port-to-rust` D10).
fn state() -> Rc<State> {
    State::builder(Baseline::V6)
        .without_server()
        .build()
        .expect("a client-side state needs no compositor")
}

/// Announces `wp_viewporter` on the proxy's own registry so `settle_forwarded`
/// has the upstream viewporter it mirrors deferred viewports through.
fn bind_proxy_viewporter(state: &Rc<State>, routing: &Rc<Routing>) {
    let registry = state.create_object::<WlRegistry>(1);
    let mut proxy_registry = ProxyRegistry::new(routing, &routing.globals(), &registry);
    WlRegistryHandler::handle_global(
        &mut proxy_registry,
        &registry,
        1,
        ObjectInterface::WpViewporter,
        1,
    );
}

/// A viewport the app created before its window was mapped is settled
/// when the surface passes through instead of docking (D8): it would
/// otherwise wait for a panel slot the window can never take, and a
/// fractional-scale app would draw at the wrong size.
#[test]
fn a_forwarded_surfaces_waiting_viewport_is_mirrored() {
    let state = state();
    let routing = Routing::new(PanelSettings::built_in());
    let viewporter = state.create_object::<WpViewporter>(1);
    let viewport = state.create_object::<WpViewport>(1);
    let surface = state.create_object::<WlSurface>(6);
    let surface_id = surface.unique_id();

    let mut app_viewporter = ClientWpViewporter::new(&viewporter, &routing);
    WpViewporterHandler::handle_get_viewport(&mut app_viewporter, &viewporter, &viewport, &surface);
    assert_eq!(
        routing.globals().viewport().kept(surface_id),
        Some(Kept::Deferred),
        "a viewport made before the window mapping waits"
    );

    let globals = routing.globals();
    mirror_deferred(
        &globals,
        &viewporter,
        surface_id,
        &viewport,
        &surface,
        AppViewport::none(),
    );
    assert_eq!(
        routing.globals().viewport().kept(surface_id),
        Some(Kept::Mirrored),
        "a forwarded surface's viewport is no longer the panel's"
    );
    assert!(
        routing.globals().has_app_viewport(surface_id),
        "the proxy's own viewport keeps off that surface (D8)"
    );
}

/// A viewport the app creates after its toplevel was forwarded is mirrored at
/// once (D8): winit and every sctk client make the toplevel first and the
/// viewport second, so the forward settled nothing, and a deferred viewport
/// would wait for a panel slot the window can never take. The compositor then
/// never got the destination, and a fractional-scale window drew its buffer
/// at its physical size.
#[test]
fn a_viewport_made_after_its_surface_was_forwarded_is_mirrored() {
    let state = state();
    let routing = Routing::new(PanelSettings::built_in());
    let viewporter = state.create_object::<WpViewporter>(1);
    let viewport = state.create_object::<WpViewport>(1);
    let surface = state.create_object::<WlSurface>(6);
    let surface_id = surface.unique_id();

    settle_forwarded(&routing, surface_id);
    let mut app_viewporter = ClientWpViewporter::new(&viewporter, &routing);
    WpViewporterHandler::handle_get_viewport(&mut app_viewporter, &viewporter, &viewport, &surface);

    assert_eq!(
        routing.globals().viewport().kept(surface_id),
        Some(Kept::Mirrored),
        "a forwarded surface's later viewport is no longer the panel's"
    );
    assert!(
        routing.globals().has_app_viewport(surface_id),
        "the app's viewport reaches the compositor (D8)"
    );
}

/// A viewport created on a surface before `wl_subcompositor.get_subsurface`
/// turns it into a subsurface while the panel slot is empty is mirrored as
/// soon as it takes the subsurface role (D8): a subsurface can never take the
/// panel slot, so leaving its viewport deferred dropped `set_destination` on
/// scaled inline-video subsurfaces of unpinned windows.
#[test]
fn a_subsurfaces_waiting_viewport_is_mirrored_on_get_subsurface() {
    let state = state();
    let routing = Routing::new(PanelSettings::built_in());
    bind_proxy_viewporter(&state, &routing);
    let viewporter = state.create_object::<WpViewporter>(1);
    let viewport = state.create_object::<WpViewport>(1);
    let subcompositor = state.create_object::<WlSubcompositor>(1);
    let subsurface = state.create_object::<WlSubsurface>(1);
    let surface = state.create_object::<WlSurface>(6);
    let parent = state.create_object::<WlSurface>(6);
    let surface_id = surface.unique_id();

    let mut app_viewporter = ClientWpViewporter::new(&viewporter, &routing);
    WpViewporterHandler::handle_get_viewport(&mut app_viewporter, &viewporter, &viewport, &surface);
    assert_eq!(
        routing.globals().viewport().kept(surface_id),
        Some(Kept::Deferred),
        "a viewport made before the surface takes a role waits"
    );

    let mut app_subcompositor = ClientWlSubcompositor::new(&subcompositor, &routing);
    WlSubcompositorHandler::handle_get_subsurface(
        &mut app_subcompositor,
        &subcompositor,
        &subsurface,
        &surface,
        &parent,
    );

    assert_eq!(
        routing.globals().viewport().kept(surface_id),
        Some(Kept::Mirrored),
        "a subsurface's waiting viewport mirrors once it takes the subsurface role"
    );
    assert!(
        routing.globals().has_app_viewport(surface_id),
        "the subsurface's viewport reaches the compositor (D8)"
    );
}

/// A viewport created on a surface after `wl_subcompositor.get_subsurface`
/// gave it the subsurface role while the panel slot is empty mirrors at once
/// (D8): the surface is already known not to be the panel's.
#[test]
fn a_viewport_made_after_get_subsurface_is_mirrored() {
    let state = state();
    let routing = Routing::new(PanelSettings::built_in());
    let viewporter = state.create_object::<WpViewporter>(1);
    let viewport = state.create_object::<WpViewport>(1);
    let subcompositor = state.create_object::<WlSubcompositor>(1);
    let subsurface = state.create_object::<WlSubsurface>(1);
    let surface = state.create_object::<WlSurface>(6);
    let parent = state.create_object::<WlSurface>(6);
    let surface_id = surface.unique_id();

    let mut app_subcompositor = ClientWlSubcompositor::new(&subcompositor, &routing);
    WlSubcompositorHandler::handle_get_subsurface(
        &mut app_subcompositor,
        &subcompositor,
        &subsurface,
        &surface,
        &parent,
    );
    let mut app_viewporter = ClientWpViewporter::new(&viewporter, &routing);
    WpViewporterHandler::handle_get_viewport(&mut app_viewporter, &viewporter, &viewport, &surface);

    assert_eq!(
        routing.globals().viewport().kept(surface_id),
        Some(Kept::Mirrored),
        "a subsurface's later viewport mirrors at once"
    );
    assert!(
        routing.globals().has_app_viewport(surface_id),
        "the subsurface's viewport reaches the compositor (D8)"
    );
}
