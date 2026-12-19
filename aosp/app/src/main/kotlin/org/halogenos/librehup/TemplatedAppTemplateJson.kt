// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup

internal interface TemplatedAppTemplateJson : TemplatedAppTripJson {
    fun WireJsonValue.template(template: Template) =
        when (template) {
            is NavigationTemplate -> tagged("navigation") { navigation(template) }
            is MapWithContentTemplate -> tagged("map_with_content") { mapWithContent(template) }
            is PlaceListMapTemplate -> tagged("place_list_map") { placeListMap(template) }
            is TabTemplate -> tagged("tab") { tab(template) }
            is SearchTemplate -> tagged("search") { search(template) }
            is SignInTemplate -> tagged("sign_in") { signIn(template) }
            is LongMessageTemplate -> tagged("long_message") { longMessage(template) }
            is MediaPlaybackTemplate -> tagged("media_playback") { optionalHeader("header", template.header) }
            is InCallTemplate -> tagged("in_call") { inCall(template) }
            is TelephoneKeypadTemplate -> tagged("telephone_keypad") { telephoneKeypad(template) }
            is ListTemplate -> tagged("list") { list(template) }
            is GridTemplate -> tagged("grid") { grid(template) }
            is PaneTemplate -> tagged("pane") { pane(template) }
            is MessageTemplate -> tagged("message") { message(template) }
            is SectionedItemTemplate -> tagged("sectioned_item") { sectionedItem(template) }
            is MapTemplate -> tagged("map") { mapTemplate(template) }
            is PlaceListNavigationTemplate -> tagged("place_list_navigation") { placeListNavigation(template) }
            is RoutePreviewNavigationTemplate -> tagged("route_preview_navigation") { routePreviewNavigation(template) }
        }

    fun WireJsonValue.tagged(type: String, fields: WireJsonObject.() -> Unit) =
        obj {
            field("type", type)
            fields()
        }

    fun WireJsonObject.map(strip: ActionStrip?, panMode: PanModeDelegate?) {
        json.targets.panMode = panMode
        obj("map") {
            actionStrip("action_strip", strip)
            field("follows_pan_mode", panMode != null)
        }
    }

    fun WireJsonObject.navigation(template: NavigationTemplate) {
        field("info", template.navigationInfo) { navigationInfo(it) }
        field("destination_estimate", template.destinationTravelEstimate) { travelEstimate(it) }
        actionStrip("action_strip", template.actionStrip)
        map(template.mapActionStrip, template.panModeDelegate)
        color("background", template.backgroundColor)
    }

    fun WireJsonObject.mapWithContent(template: MapWithContentTemplate) {
        field("content") { template(template.contentTemplate) }
        actionStrip("action_strip", template.actionStrip)
        map(template.mapController?.mapActionStrip, template.mapController?.panModeDelegate)
    }

    fun WireJsonObject.mapTemplate(template: MapTemplate) {
        optionalHeader("header", template.header)
        val pane = template.pane
        val items = template.itemList
        when {
            pane != null -> obj("content") {
                field("type", "pane")
                field("pane", pane.takeUnless { it.isLoading }) { pane(it) }
            }
            items != null -> obj("content") {
                field("type", "items")
                field("rows") { rows(items) }
            }
        }
        actionStrip("action_strip", template.actionStrip)
        map(template.mapController?.mapActionStrip, template.mapController?.panModeDelegate)
    }

    fun WireJsonObject.placeListNavigation(template: PlaceListNavigationTemplate) {
        json.targets.contentRefresh = template.onContentRefreshDelegate
        headerOrTitle("header", template.header, template.title, template.headerAction)
        loadingRows("items", template.itemList, template.isLoading)
        actionStrip("action_strip", template.actionStrip)
        map(template.mapActionStrip, template.panModeDelegate)
        field("refreshes_on_request", template.onContentRefreshDelegate != null)
    }

    fun WireJsonObject.routePreviewNavigation(template: RoutePreviewNavigationTemplate) {
        headerOrTitle("header", template.header, template.title, template.headerAction)
        loadingRows("items", template.itemList, template.isLoading)
        action("navigate", template.navigateAction)
        actionStrip("action_strip", template.actionStrip)
        map(template.mapActionStrip, template.panModeDelegate)
    }

    fun WireJsonObject.loadingRows(name: String, list: ItemList?, loading: Boolean) {
        if (loading || list == null) return
        field(name) { rows(list) }
    }

    fun WireJsonObject.placeListMap(template: PlaceListMapTemplate) {
        json.targets.contentRefresh = template.onContentRefreshDelegate
        titleHeader("header", template.title, template.headerAction)
        loadingRows("items", template.itemList, template.isLoading)
        actionStrip("action_strip", template.actionStrip)
        place("anchor", template.anchor)
        field("shows_current_location", template.isCurrentLocationEnabled)
        field("refreshes_on_request", template.onContentRefreshDelegate != null)
    }

    fun WireJsonObject.list(template: ListTemplate) {
        header("header", template.header)
        if (!template.isLoading) {
            val single = template.singleList
            obj("content") {
                if (single != null) {
                    field("type", "single")
                    field("rows") { rows(single) }
                } else {
                    field("type", "sections")
                    array("sections", template.sectionedLists) { sectioned ->
                        obj {
                            field("header", requiredText(sectioned.header, "a list section"))
                            field("rows") { rows(sectioned.itemList) }
                        }
                    }
                }
            }
        }
        separateActionStrip(template.actionStrip, template.header)
        actions("floating_actions", template.actions)
    }

    fun WireJsonObject.grid(template: GridTemplate) {
        header("header", template.header)
        val list = template.singleList
        if (!template.isLoading && list != null) {
            obj("grid") {
                field("items") { gridItems(list.items.filterIsInstance<GridItem>(), list.noItemsMessage) }
                field("item_size", requiredSpellingOf<GridTemplateItemSizeSpelling, Int>(template.itemSize).wire)
                field(
                    "image_shape",
                    requiredSpellingOf<GridTemplateImageShapeSpelling, Int>(template.itemImageShape).wire,
                )
            }
        }
        separateActionStrip(template.actionStrip, template.header)
        actions("floating_actions", template.actions)
    }

    fun WireJsonObject.pane(template: PaneTemplate) {
        header("header", template.header)
        template.pane.takeUnless { it.isLoading }?.let { field("pane") { pane(it) } }
        separateActionStrip(template.actionStrip, template.header)
    }

    fun WireJsonObject.message(template: MessageTemplate) {
        header("header", template.header)
        if (!template.isLoading) {
            obj("body") {
                icon("icon", template.icon)
                field("message", requiredText(template.message, "a message"))
                field("debug_message", text(template.debugMessage))
            }
        }
        actions("actions", template.actions)
        separateActionStrip(template.actionStrip, template.header)
    }

    fun WireJsonObject.separateActionStrip(strip: ActionStrip?, header: Header?) =
        actionStrip("action_strip", strip?.takeUnless { it.actions == header?.endHeaderActions })

    fun WireJsonObject.longMessage(template: LongMessageTemplate) {
        titleHeader("header", template.title, template.headerAction)
        field("message", requiredText(template.message, "a long message"))
        actions("actions", template.actions)
        actionStrip("action_strip", template.actionStrip)
    }

    fun WireJsonObject.search(template: SearchTemplate) {
        json.targets.search = template.searchCallbackDelegate
        action("header_action", template.headerAction)
        field("initial_text", template.initialSearchText.orEmpty())
        field("hint", template.searchHint)
        loadingRows("results", template.itemList, template.isLoading)
        actionStrip("action_strip", template.actionStrip)
        field("shows_keyboard_first", template.isShowKeyboardByDefault)
    }

    fun WireJsonObject.signIn(template: SignInTemplate) {
        titleHeader("header", template.title, template.headerAction)
        if (!template.isLoading) {
            obj("method") {
                signInMethod(
                    requireNotNull(template.signInMethod) { "The templated app sent sign-in without its method" },
                )
            }
        }
        field("instructions", text(template.instructions))
        field("additional_text", text(template.additionalText))
        actions("actions", template.actions)
        actionStrip("action_strip", template.actionStrip)
    }

    fun WireJsonObject.signInMethod(method: SignInMethod) =
        when (method) {
            is SignInMethod.Input -> {
                json.targets.signIn = method.inputCallbackDelegate
                field("type", "input")
                field("hint", text(method.hint))
                field("default_value", text(method.defaultValue))
                field("error_message", text(method.errorMessage))
                field("kind", requiredSpellingOf<InputKindSpelling, Int>(method.inputType).wire)
                field("keyboard", requiredSpellingOf<KeyboardSpelling, Int>(method.keyboardType).wire)
                field("shows_keyboard_first", method.isShowKeyboardByDefault)
            }
            is SignInMethod.Pin -> {
                field("type", "pin")
                field("pin", requiredText(method.pinCode, "a sign-in pin"))
            }
            is SignInMethod.QrCode -> {
                field("type", "qr_code")
                field("url", method.uri.toString())
            }
            is SignInMethod.Provider -> {
                field("type", "provider")
                field("action") { action(method.action, clickOf(method.action)) }
            }
        }

    fun WireJsonObject.tab(template: TabTemplate) {
        json.targets.tabs = template.tabCallbackDelegate
        action("header_action", template.headerAction)
        array("tabs", template.tabs) { tab ->
            obj {
                field("title", requiredText(tab.title, "a tab"))
                icon("icon", tab.icon)
                field("content_id", tab.contentId)
            }
        }
        if (!template.isLoading) {
            obj("active") {
                field("content_id", template.activeTabContentId)
                field("template") {
                    template(
                        requireNotNull(template.activeTemplate) { "The templated app sent tabs without their content" },
                    )
                }
            }
        }
    }

    fun WireJsonObject.sectionedItem(template: SectionedItemTemplate) {
        optionalHeader("header", template.header)
        if (!template.isLoading) array("sections", template.sections) { section(it) }
        actions("actions", template.actions)
        field("indexing", requiredSpellingOf<IndexingSpelling, Int>(template.alphabeticalIndexingStrategy).wire)
    }

    fun WireJsonObject.inCall(template: InCallTemplate) {
        optionalHeader("header", template.header)
        if (!template.isLoading) {
            obj("caller") {
                icon("icon", template.icon)
                field("title", text(template.title))
                array("texts", template.texts.mapNotNull(::text)) { string(it) }
            }
        }
        actions("actions", template.actions)
    }

    fun WireJsonObject.telephoneKeypad(template: TelephoneKeypadTemplate) {
        json.targets.keypad = template.telephoneKeypadCallbackDelegate
        json.targets.phoneNumber = template.phoneNumberChangedDelegate
        optionalHeader("header", template.header)
        field("phone_number", template.phoneNumber.orEmpty())
        action("primary_action", template.primaryAction)
        obj("key_texts") {
            template.keySecondaryTexts.forEach { (key, keyText) ->
                val spelling = spellingOf<KeypadKeySpelling, Int>(key) ?: return@forEach
                field(spelling.wire, text(keyText))
            }
        }
    }
}
