// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

macro_rules! scene {
    ($name:ident, $steps:literal,$condition:literal) => {
        branch!(
            $name,
            r"image scout red hat = Solid('#f00')
image scout red cap = Solid('#0f0')
image scout blue = Solid('#00f')
",
            $steps,
            $condition
        );
    };
}
scene!(
    enumerate_images,
    "",
    "'scout red hat' in renpy.list_images() and 'scout' in renpy.get_available_image_tags()"
);
scene!(
    attribute_filter,
    "",
    "set(renpy.get_available_image_attributes('scout', ('red',))) == {('red','hat'),('red','cap')}"
);
scene!(
    missing_tag,
    "",
    "renpy.get_available_image_attributes('absent_scout') == []"
);
scene!(
    ambiguous,
    "",
    "renpy.check_image_attributes('scout', ('red',)) is None"
);
scene!(
    negative_attribute,
    "",
    "renpy.check_image_attributes('scout', ('red','-cap')) == ('red','hat')"
);
scene!(
    attribute_order,
    "",
    "renpy.check_image_attributes('scout', ('hat','red')) == ('red','hat')"
);
scene!(
    registered_lookup,
    "",
    "renpy.get_registered_image(('scout','blue')) is renpy.get_registered_image('scout blue') and renpy.get_registered_image('scout blue') is not None"
);
scene!(
    missing_registration,
    "",
    "renpy.get_registered_image('scout purple') is None"
);
scene!(
    hidden_default,
    "",
    "renpy.get_attributes('scout', if_hidden='absent') == 'absent'"
);
scene!(
    replace_attributes,
    "    show scout red hat\n    show scout blue\n",
    "renpy.get_attributes('scout') == ('blue',)"
);
scene!(
    reorder,
    "    show scout blue zorder 3\n    $ renpy.change_zorder('master','scout',12)\n",
    "('scout',12) in renpy.get_zorder_list('master') and ('scout',3) not in renpy.get_zorder_list('master')"
);
scene!(
    independent_tags,
    "    show scout red cap as left_scout\n    show scout blue as right_scout\n    hide left_scout\n",
    "set(renpy.get_showing_tags()) == {'right_scout'}"
);
