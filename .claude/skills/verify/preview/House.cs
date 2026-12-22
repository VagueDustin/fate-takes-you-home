// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

using System.Text.Json.Nodes;
using FateTakesYouHome.Tests;

namespace FateTakesYouHome.Preview;

/// <summary>An invented house. Never put a real entity, room or reading in here.</summary>
internal static class House
{
    private static readonly (string Id, string State, string Name, string Area, JsonObject Extra)[] Entities =
    [
        ("light.reading_lamp", "on", "Reading Lamp", "library",
            new() { ["brightness"] = 170, ["supported_color_modes"] = new JsonArray("brightness") }),
        ("light.long_table", "off", "Long Table", "great_hall", new()),
        ("switch.kettle", "off", "Kettle", "great_hall", new()),
        ("lock.front_gate", "locked", "Front Gate", "great_hall", new()),
        ("cover.tall_curtains", "open", "Tall Curtains", "library", new() { ["current_position"] = 100 }),
        ("climate.library", "heat", "Library Heating", "library",
            new() { ["current_temperature"] = 19.5, ["temperature"] = 21, ["min_temp"] = 7, ["max_temp"] = 30 }),
        ("sensor.cellar_temperature", "11.4", "Cellar Temperature", "cellar",
            new() { ["unit_of_measurement"] = "°C", ["device_class"] = "temperature" }),
        ("binary_sensor.cellar_door", "off", "Cellar Door", "cellar", new() { ["device_class"] = "door" }),
        ("fan.cellar", "unavailable", "Cellar Fan", "cellar", new()),
        ("automation.dusk", "on", "Dusk Routine", "great_hall", new()),
    ];

    public static IEnumerable<string> Pinned => Entities.Take(6).Select(e => e.Id);

    public static JsonArray States => new([.. Entities.Select(e => State(e.Id, e.State))]);

    public static JsonArray Areas => new(
        Area("library", "Library"), Area("great_hall", "Great Hall"), Area("cellar", "Cellar"));

    public static JsonArray Registry => new([.. Entities.Select(e => new JsonObject
    {
        ["entity_id"] = e.Id,
        ["area_id"] = e.Area,
        ["platform"] = "demo",
    })]);

    /// <summary>
    /// Changes the invented house when a tile is used, as Home Assistant would, so that a click
    /// has a visible result.
    /// </summary>
    public static async Task AnswerServiceCallsAsync(FakeHomeAssistantServer server)
    {
        int seen = 0;
        Dictionary<string, string> states = Entities.ToDictionary(e => e.Id, e => e.State);

        while (true)
        {
            await Task.Delay(100);

            foreach (JsonNode call in server.Received.Skip(seen).ToArray())
            {
                seen++;

                if (call["type"]?.GetValue<string>() != "call_service"
                    || call["target"]?["entity_id"] is not JsonValue target
                    || !target.TryGetValue(out string? id)
                    || !states.TryGetValue(id, out string? state))
                {
                    continue;
                }

                string service = call["service"]!.GetValue<string>();
                states[id] = service switch
                {
                    "turn_on" => "on",
                    "turn_off" => "off",
                    "toggle" => state == "on" ? "off" : "on",
                    "lock" => "locked",
                    "unlock" => "unlocked",
                    "open_cover" => "open",
                    "close_cover" => "closed",
                    _ => state,
                };

                Console.WriteLine($"{service} {id}: {state} -> {states[id]}");
                await server.PushStateChangedAsync(id, State(id, states[id]));
            }
        }
    }

    private static JsonObject State(string id, string state)
    {
        (string Id, string State, string Name, string Area, JsonObject Extra) entity =
            Entities.First(e => e.Id == id);

        var attributes = (JsonObject)entity.Extra.DeepClone();
        attributes["friendly_name"] = entity.Name;

        return new JsonObject
        {
            ["entity_id"] = id,
            ["state"] = state,
            ["attributes"] = attributes,
            ["last_changed"] = DateTimeOffset.UtcNow.ToString("O"),
            ["last_updated"] = DateTimeOffset.UtcNow.ToString("O"),
        };
    }

    private static JsonObject Area(string id, string name) =>
        new() { ["area_id"] = id, ["name"] = name };
}
